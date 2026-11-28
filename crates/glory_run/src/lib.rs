//! `glory_run`: the engine's command line for the runner (session 5, the dev3pack slice).
//!
//! It owns every number, so the TypeScript runner holds no maths: it builds the slice world, applies one
//! update (the leaders' choices in people-id order, then the update's world years), keeps each people's
//! index bases (a SPLIT rebases the keeper so the split itself leaves its index flat; the new people
//! starts at exactly 100), previews where each people's index lands under each choice, and replays the
//! whole log to check the saved state. Output is JSON on stdout.
//!
//! State folder: `start.bin` (start snapshot), `world.bin` (current snapshot), `log.txt` (one input per
//! line: `choose <people> <EXPAND|SPLIT|HOLD>` or `advance <years>`), `bases.txt` (one line per people:
//! headcount, food and skills bases, fixed point).
//!
//! Slice world rules (his calls, 28 Nov): food is the LandFood stand-in; only leaders split (the
//! automatic split is off: `split_at` = never); skills stay at their base (stand-in).

use glory_engine::food::{LandFood, NEAR_DENSITY, start_headcount, territory_m2};
use glory_engine::log::{Input, replay};
use glory_engine::map::START_SEA_LEVEL;
use glory_engine::people::{Constants, People};
use glory_engine::sites::{START_SITES, home_cell};
use glory_engine::world::{Choice, Event, FoodLaw, World};
use glory_index::{Bases, ONE, Parts, index, rebase};
use std::fs;
use std::path::{Path, PathBuf};

pub const FOOD: LandFood = LandFood {
    density: NEAR_DENSITY,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunError(pub String);

fn err<T>(msg: impl Into<String>) -> Result<T, RunError> {
    Err(RunError(msg.into()))
}

/// The slice world's constants: the main world's, with the automatic split turned off.
pub fn slice_constants() -> Constants {
    Constants {
        split_at: u64::MAX,
        ..Constants::main_world()
    }
}

/// The 11 start peoples on their home cells, each at the start size rule (what its home cell feeds).
pub fn start_world() -> World {
    let c = slice_constants();
    let homes: Vec<u32> = START_SITES
        .iter()
        .map(|s| home_cell(s, START_SEA_LEVEL).expect("every start site has a home cell"))
        .collect();
    let peoples = homes
        .iter()
        .zip(0u32..)
        .map(|(&h, id)| {
            People::stationary(id, start_headcount(h, START_SEA_LEVEL, NEAR_DENSITY), &c)
        })
        .collect();
    World::new(peoples, &homes, c, START_SEA_LEVEL).expect("start homes are valid")
}

pub fn choice_name(c: Choice) -> &'static str {
    match c {
        Choice::Expand => "EXPAND",
        Choice::Split => "SPLIT",
        Choice::Hold => "HOLD",
    }
}

pub fn parse_choice(s: &str) -> Result<Choice, RunError> {
    match s {
        "EXPAND" => Ok(Choice::Expand),
        "SPLIT" => Ok(Choice::Split),
        "HOLD" => Ok(Choice::Hold),
        _ => err(format!("unknown choice {s:?}")),
    }
}

fn log_line(i: &Input) -> String {
    match *i {
        Input::Advance { years } => format!("advance {years}"),
        Input::Choose { people, choice } => format!("choose {people} {}", choice_name(choice)),
        Input::Merge { into, from } => format!("merge {into} {from}"),
    }
}

fn parse_log(text: &str) -> Result<Vec<Input>, RunError> {
    let num = |s: &str| {
        s.parse::<u32>()
            .map_err(|_| RunError(format!("bad number {s:?}")))
    };
    text.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let w: Vec<&str> = l.split(' ').collect();
            match w.as_slice() {
                ["advance", y] => Ok(Input::Advance { years: num(y)? }),
                ["choose", p, c] => Ok(Input::Choose {
                    people: num(p)?,
                    choice: parse_choice(c)?,
                }),
                ["merge", a, b] => Ok(Input::Merge {
                    into: num(a)?,
                    from: num(b)?,
                }),
                _ => err(format!("bad log line {l:?}")),
            }
        })
        .collect()
}

/// A people's three index parts now. Skills stay at 1 (the stand-in).
pub fn parts(w: &World, i: usize) -> Parts {
    let id = u32::try_from(i).expect("small");
    Parts {
        headcount: w.peoples[i].headcount(),
        food: u128::try_from(FOOD.food(w, id, w.year).max(0)).expect("non-negative"),
        skills: 1,
    }
}

/// A people's index (fixed point, 100 = `100 * ONE`); 0 once it is gone.
pub fn index_of(w: &World, bases: &[Bases], i: usize) -> u128 {
    if !w.peoples[i].is_alive() {
        return 0;
    }
    index(&parts(w, i), &bases[i]).expect("bases are never zero")
}

/// One update: `choices` (people id order) then `years`. Rebases the keeper of a SPLIT and gives the new
/// people bases from its own parts. Refuses an automatic split (the slice world has none).
pub fn apply_update(
    w: &mut World,
    bases: &mut Vec<Bases>,
    choices: &[(u32, Choice)],
    years: u32,
) -> Result<Vec<Event>, RunError> {
    Ok(apply_update_with_splits(w, bases, choices, years)?.0)
}

/// A SPLIT's parts, for the feed program: it rebases the keeper on-chain from `before` -> `after` and
/// starts the new people's feed from `new`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SplitParts {
    pub people: u32,
    pub new_people: u32,
    pub before: Parts,
    pub after: Parts,
    pub new: Parts,
}

/// `apply_update`, also returning each SPLIT's parts.
pub fn apply_update_with_splits(
    w: &mut World,
    bases: &mut Vec<Bases>,
    choices: &[(u32, Choice)],
    years: u32,
) -> Result<(Vec<Event>, Vec<SplitParts>), RunError> {
    let mut events = Vec::new();
    let mut splits = Vec::new();
    for &(id, c) in choices {
        let i = usize::try_from(id).expect("small");
        let before = parts(w, i);
        let ev = w
            .choose(id, c)
            .map_err(|e| RunError(format!("people {id}: {e:?}")))?;
        if let Event::Split { new_people, .. } = ev {
            bases[i] = rebase(&before, &bases[i], &parts(w, i))
                .map_err(|e| RunError(format!("rebase {id}: {e:?}")))?;
            let n = usize::try_from(new_people).expect("small");
            if n != bases.len() {
                return err("new people id out of step with the bases");
            }
            bases.push(Bases::from_parts(&parts(w, n)));
            splits.push(SplitParts {
                people: id,
                new_people,
                before,
                after: parts(w, i),
                new: parts(w, n),
            });
        }
        events.push(ev);
    }
    let ran = w.advance_years(years, &FOOD);
    if ran.iter().any(|e| matches!(e, Event::Split { .. })) {
        return err("an automatic split happened; the slice world has none");
    }
    events.extend(ran);
    Ok((events, splits))
}

/// One update as logged: the choices (people id order), then its world years.
type Update = (Vec<(u32, Choice)>, u32);

/// Every update in a log: the choices before each `advance`, then its years.
fn updates(log: &[Input]) -> Result<Vec<Update>, RunError> {
    let mut out = Vec::new();
    let mut pending = Vec::new();
    for i in log {
        match *i {
            Input::Choose { people, choice } => pending.push((people, choice)),
            Input::Advance { years } => out.push((std::mem::take(&mut pending), years)),
            Input::Merge { .. } => return err("merges are not part of the slice"),
        }
    }
    if !pending.is_empty() {
        return err("log ends with choices and no advance");
    }
    Ok(out)
}

/// The saved run.
pub struct Run {
    pub dir: PathBuf,
    pub world: World,
    pub log: Vec<Input>,
    pub bases: Vec<Bases>,
}

impl Run {
    pub fn update(&self) -> usize {
        self.log
            .iter()
            .filter(|i| matches!(i, Input::Advance { .. }))
            .count()
    }

    fn log_text(&self) -> String {
        self.log.iter().map(|i| log_line(i) + "\n").collect()
    }

    pub fn log_hash(&self) -> [u8; 32] {
        glory_math::sha256(self.log_text().as_bytes())
    }

    fn save(&self) -> Result<(), RunError> {
        let io = |e: std::io::Error| RunError(format!("write: {e}"));
        let bases: String = self
            .bases
            .iter()
            .map(|b| format!("{} {} {}\n", b.headcount, b.food, b.skills))
            .collect();
        fs::write(self.dir.join("world.bin"), self.world.to_bytes()).map_err(io)?;
        fs::write(self.dir.join("log.txt"), self.log_text()).map_err(io)?;
        fs::write(self.dir.join("bases.txt"), bases).map_err(io)?;
        Ok(())
    }
}

fn read(dir: &Path, name: &str) -> Result<Vec<u8>, RunError> {
    fs::read(dir.join(name)).map_err(|e| RunError(format!("read {name}: {e}")))
}

pub fn load(dir: &Path) -> Result<Run, RunError> {
    let world = World::from_bytes(&read(dir, "world.bin")?)
        .map_err(|e| RunError(format!("world.bin: {e:?}")))?;
    let log = parse_log(&String::from_utf8_lossy(&read(dir, "log.txt")?))?;
    let mut bases = Vec::new();
    for l in String::from_utf8_lossy(&read(dir, "bases.txt")?).lines() {
        let v: Vec<u128> = l
            .split(' ')
            .map(|s| {
                s.parse()
                    .map_err(|_| RunError(format!("bad bases line {l:?}")))
            })
            .collect::<Result<_, _>>()?;
        let [headcount, food, skills] = v[..] else {
            return err(format!("bad bases line {l:?}"));
        };
        bases.push(Bases {
            headcount,
            food,
            skills,
        });
    }
    if bases.len() != world.peoples.len() {
        return err("one bases line per people");
    }
    Ok(Run {
        dir: dir.to_path_buf(),
        world,
        log,
        bases,
    })
}

/// Make a new run in `dir` (must not hold one already).
pub fn init(dir: &Path) -> Result<String, RunError> {
    if dir.join("world.bin").exists() {
        return err("a run already exists here");
    }
    fs::create_dir_all(dir).map_err(|e| RunError(format!("mkdir: {e}")))?;
    let world = start_world();
    fs::write(dir.join("start.bin"), world.to_bytes())
        .map_err(|e| RunError(format!("write: {e}")))?;
    let bases = (0..world.peoples.len())
        .map(|i| Bases::from_parts(&parts(&world, i)))
        .collect();
    let run = Run {
        dir: dir.to_path_buf(),
        world,
        log: Vec::new(),
        bases,
    };
    run.save()?;
    Ok(state_json(&run, &[]))
}

/// Parse "0=EXPAND,1=HOLD,..." into (id, choice) sorted by id. Every living people exactly once.
pub fn parse_choices(w: &World, text: &str) -> Result<Vec<(u32, Choice)>, RunError> {
    let mut out = Vec::new();
    for part in text.split(',').filter(|p| !p.is_empty()) {
        let Some((id, c)) = part.split_once('=') else {
            return err(format!("bad choice {part:?}"));
        };
        let id: u32 = id
            .parse()
            .map_err(|_| RunError(format!("bad people id {id:?}")))?;
        out.push((id, parse_choice(c)?));
    }
    out.sort_by_key(|&(id, _)| id);
    if out.windows(2).any(|p| p[0].0 == p[1].0) {
        return err("a people chose twice");
    }
    let living: Vec<u32> = w
        .peoples
        .iter()
        .filter(|p| p.is_alive())
        .map(|p| p.id)
        .collect();
    let chosen: Vec<u32> = out.iter().map(|&(id, _)| id).collect();
    if chosen != living {
        return err(format!(
            "choices must cover exactly the living peoples {living:?}, got {chosen:?}"
        ));
    }
    Ok(out)
}

/// Run one update and save it.
pub fn step(dir: &Path, years: u32, choices: &str) -> Result<String, RunError> {
    let mut run = load(dir)?;
    let chosen = parse_choices(&run.world, choices)?;
    let mut world = run.world.clone();
    let mut bases = run.bases.clone();
    let (events, splits) = apply_update_with_splits(&mut world, &mut bases, &chosen, years)?;
    run.world = world;
    run.bases = bases;
    for &(people, choice) in &chosen {
        run.log.push(Input::Choose { people, choice });
    }
    run.log.push(Input::Advance { years });
    run.save()?;
    Ok(state_json_with(&run, &events, &splits))
}

/// Where each living people's index lands after `years` under each choice, the others holding. Public
/// data only; nothing is saved. (An EXPAND's cell can differ in the real update if a people with a lower
/// id takes it first.)
pub fn preview(dir: &Path, years: u32) -> Result<String, RunError> {
    let run = load(dir)?;
    let mut rows = Vec::new();
    for p in run.world.peoples.iter().filter(|p| p.is_alive()) {
        let i = usize::try_from(p.id).expect("small");
        let mut cells = Vec::new();
        for c in [Choice::Hold, Choice::Expand, Choice::Split] {
            let mut w = run.world.clone();
            let mut b = run.bases.clone();
            let ev = apply_update(&mut w, &mut b, &[(p.id, c)], years)?;
            let acted = !matches!(
                ev[0],
                Event::ExpandBlocked { .. } | Event::SplitBlocked { .. }
            );
            cells.push(format!(
                "\"{}\":{{\"index\":\"{}\",\"acts\":{acted}}}",
                choice_name(c),
                fixed(index_of(&w, &b, i))
            ));
        }
        rows.push(format!(
            "{{\"id\":{},\"now\":\"{}\",{}}}",
            p.id,
            fixed(index_of(&run.world, &run.bases, i)),
            cells.join(",")
        ));
    }
    Ok(format!(
        "{{\"update\":{},\"years\":{years},\"peoples\":[{}]}}",
        run.update(),
        rows.join(",")
    ))
}

/// Replay `start.bin` + `log.txt` from scratch and check the saved world and bases match exactly.
pub fn verify(dir: &Path) -> Result<String, RunError> {
    let run = load(dir)?;
    let start = World::from_bytes(&read(dir, "start.bin")?)
        .map_err(|e| RunError(format!("start.bin: {e:?}")))?;
    if start.to_bytes() != start_world().to_bytes() {
        return err("start.bin is not the slice start world");
    }
    // The plain engine replay of the log...
    let (replayed, _) =
        replay(&start, &run.log, &FOOD).map_err(|e| RunError(format!("replay: {e:?}")))?;
    // ...and the update-by-update path that also rebuilds the bases.
    let mut w = start.clone();
    let mut bases: Vec<Bases> = (0..w.peoples.len())
        .map(|i| Bases::from_parts(&parts(&w, i)))
        .collect();
    for (choices, years) in updates(&run.log)? {
        apply_update(&mut w, &mut bases, &choices, years)?;
    }
    if replayed.to_bytes() != run.world.to_bytes() || w.to_bytes() != run.world.to_bytes() {
        return err("the saved world does not match the replay");
    }
    if bases != run.bases {
        return err("the saved bases do not match the replay");
    }
    Ok(format!(
        "{{\"ok\":true,\"update\":{},\"state_hash\":\"{}\",\"log_hash\":\"{}\"}}",
        run.update(),
        hex(&run.world.state_hash()),
        hex(&run.log_hash())
    ))
}

pub fn state(dir: &Path) -> Result<String, RunError> {
    Ok(state_json(&load(dir)?, &[]))
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// Fixed point (10^12) as a decimal string with 12 places.
pub fn fixed(x: u128) -> String {
    let one = ONE.unsigned_abs();
    format!("{}.{:012}", x / one, x % one)
}

fn fixed_signed(x: i128) -> String {
    let s = fixed(x.unsigned_abs());
    if x < 0 { format!("-{s}") } else { s }
}

fn event_json(e: &Event) -> String {
    match *e {
        Event::Split {
            year,
            from,
            new_people,
            home,
        } => format!(
            "{{\"kind\":\"split\",\"year\":{year},\"people\":{from},\"new_people\":{new_people},\"cell\":{home}}}"
        ),
        Event::SplitBlocked { year, people } => {
            format!("{{\"kind\":\"split_blocked\",\"year\":{year},\"people\":{people}}}")
        }
        Event::Merged { year, into, from } => {
            format!("{{\"kind\":\"merged\",\"year\":{year},\"people\":{from},\"into\":{into}}}")
        }
        Event::Extinct { year, people } => {
            format!("{{\"kind\":\"extinct\",\"year\":{year},\"people\":{people}}}")
        }
        Event::Expanded { year, people, cell } => {
            format!("{{\"kind\":\"expanded\",\"year\":{year},\"people\":{people},\"cell\":{cell}}}")
        }
        Event::ExpandBlocked { year, people } => {
            format!("{{\"kind\":\"expand_blocked\",\"year\":{year},\"people\":{people}}}")
        }
        Event::Held { year, people } => {
            format!("{{\"kind\":\"held\",\"year\":{year},\"people\":{people}}}")
        }
    }
}

fn parts_json(p: &Parts) -> String {
    format!(
        "{{\"headcount\":{},\"food\":\"{}\",\"skills\":{}}}",
        p.headcount,
        fixed(p.food),
        p.skills
    )
}

fn state_json(run: &Run, events: &[Event]) -> String {
    state_json_with(run, events, &[])
}

/// The world id: SHA-256 of the start snapshot (what the feed's config records).
pub fn world_id() -> [u8; 32] {
    glory_math::sha256(&start_world().to_bytes())
}

fn state_json_with(run: &Run, events: &[Event], splits: &[SplitParts]) -> String {
    let w = &run.world;
    let peoples: Vec<String> = w
        .peoples
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let status = if p.merged_into.is_some() {
                "merged"
            } else if p.extinct {
                "extinct"
            } else {
                "alive"
            };
            let site = START_SITES
                .get(i)
                .map_or("null".to_string(), |s| format!("\"{}\"", s.people));
            let pt = parts(w, i);
            let b = &run.bases[i];
            let t = &w.territories[i];
            let cells: Vec<String> = t.cells.iter().map(u32::to_string).collect();
            format!(
                "{{\"id\":{},\"status\":\"{status}\",\"site\":{site},\"headcount\":{},\"food\":\"{}\",\"skills\":{},\"bases\":[\"{}\",\"{}\",\"{}\"],\"index\":\"{}\",\"land_km2\":{},\"home\":{},\"cells\":[{}]}}",
                p.id,
                pt.headcount,
                fixed(pt.food),
                pt.skills,
                b.headcount,
                b.food,
                b.skills,
                fixed(index_of(w, &run.bases, i)),
                territory_m2(w, i) / 1_000_000,
                t.home,
                cells.join(",")
            )
        })
        .collect();
    let events: Vec<String> = events.iter().map(event_json).collect();
    format!(
        "{{\"world_id\":\"{}\",\"update\":{},\"year\":{},\"sea_level\":\"{}\",\"density_per_100km2\":\"{}\",\"state_hash\":\"{}\",\"log_hash\":\"{}\",\"peoples\":[{}],\"events\":[{}],\"splits\":[{}]}}",
        hex(&world_id()),
        run.update(),
        w.year,
        fixed_signed(w.sea_level),
        fixed(NEAR_DENSITY.unsigned_abs()),
        hex(&w.state_hash()),
        hex(&run.log_hash()),
        peoples.join(","),
        events.join(","),
        splits
            .iter()
            .map(|x| format!(
                "{{\"people\":{},\"new_people\":{},\"before\":{},\"after\":{},\"new\":{}}}",
                x.people,
                x.new_people,
                parts_json(&x.before),
                parts_json(&x.after),
                parts_json(&x.new)
            ))
            .collect::<Vec<_>>()
            .join(",")
    )
}
