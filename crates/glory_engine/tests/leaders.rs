//! Session 5 step 1 (the dev3pack slice): the leaders' choices (EXPAND / SPLIT / HOLD) and the food
//! stand-in (density x land area / headcount). Written before the code (his rule: tests first).

use glory_engine::food::{LandFood, NEAR_DENSITY, feeds, start_headcount, territory_m2};
use glory_engine::log::{Input, replay};
use glory_engine::map::{COLS, ROWS, START_SEA_LEVEL, cell, cell_at, map, row_col};
use glory_engine::people::{Constants, People};
use glory_engine::sites::{START_SITES, home_cell};
use glory_engine::world::{Choice, Event, FoodLaw, World, WorldError};
use glory_math::ONE;
use std::collections::BTreeSet;

const FOOD: LandFood = LandFood {
    density: NEAR_DENSITY,
};

/// Inland Kenya, around Olorgesailie (land at any sea level); `dc` cells east.
fn kenya(dc: u32) -> u32 {
    let (r, c) = row_col(cell_at(-1_577_878, 36_446_228));
    cell(r, c + dc)
}

fn one_people(home: u32, headcount: u64) -> World {
    let c = Constants::main_world();
    World::new(
        vec![People::stationary(0, headcount, &c)],
        &[home],
        c,
        START_SEA_LEVEL,
    )
    .unwrap()
}

/// The 11 start peoples on their home cells, each at the start size rule.
fn start_world() -> World {
    let c = Constants::main_world();
    let homes: Vec<u32> = START_SITES
        .iter()
        .map(|s| home_cell(s, START_SEA_LEVEL).unwrap())
        .collect();
    let peoples = homes
        .iter()
        .enumerate()
        .map(|(i, &h)| {
            People::stationary(
                u32::try_from(i).unwrap(),
                start_headcount(h, START_SEA_LEVEL, NEAR_DENSITY),
                &c,
            )
        })
        .collect();
    World::new(peoples, &homes, c, START_SEA_LEVEL).unwrap()
}

fn wrapped_cols(a: u32, b: u32) -> u32 {
    let d = a.abs_diff(b);
    d.min(COLS - d)
}

/// EXPAND's cell worked out the long way: every cell one row/column step from the territory (columns
/// wrap), free, a passable step from that territory cell; then most land points, nearest to home, lowest id.
fn reference_expand(w: &World, i: usize) -> Option<u32> {
    let mp = map();
    let sea = w.sea_level;
    let taken: BTreeSet<u32> = w
        .territories
        .iter()
        .flat_map(|t| t.cells.iter().copied())
        .collect();
    let t = &w.territories[i];
    let (hr, hc) = row_col(t.home);
    let mut best: Option<(i128, i128, u32)> = None;
    for &c in &t.cells {
        let (r, col) = row_col(c);
        for dr in -1i64..=1 {
            for dc in -1i64..=1 {
                if dr == 0 && dc == 0 {
                    continue;
                }
                let nr = i64::from(r) + dr;
                if nr < 0 || nr >= i64::from(ROWS) {
                    continue;
                }
                let ncol =
                    u32::try_from((i64::from(col) + dc).rem_euclid(i64::from(COLS))).unwrap();
                let n = cell(u32::try_from(nr).unwrap(), ncol);
                if taken.contains(&n) || !mp.passable(c, n, sea) {
                    continue;
                }
                let (rr, cc) = row_col(n);
                let dy = i128::from(rr.abs_diff(hr)) * i128::from(mp.north_south_metres());
                let dx = i128::from(wrapped_cols(cc, hc)) * i128::from(mp.east_west_metres(hr));
                let key = (-mp.land_points(n, sea), dy * dy + dx * dx, n);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
    }
    best.map(|k| k.2)
}

fn assert_land_rules(w: &World) {
    let mut seen = BTreeSet::new();
    for (p, t) in w.peoples.iter().zip(&w.territories) {
        assert!(
            t.cells.windows(2).all(|x| x[0] < x[1]),
            "people {}: sorted",
            p.id
        );
        for &c in &t.cells {
            assert!(
                map().walkable(c, w.sea_level),
                "people {}: {c} is land",
                p.id
            );
            assert!(seen.insert(c), "cell {c} held twice");
        }
        if p.is_alive() {
            assert!(
                t.cells.binary_search(&t.home).is_ok(),
                "people {}: home inside",
                p.id
            );
        }
    }
}

#[test]
fn land_food_matches_the_hand_worked_kenya_cell() {
    let mp = map();
    let home = kenya(0);
    let (r, _) = row_col(home);
    assert_eq!(
        mp.land_points(home, START_SEA_LEVEL),
        900 * ONE,
        "inland: all land"
    );
    let m2 = i128::from(mp.east_west_metres(r)) * i128::from(mp.north_south_metres());
    assert_eq!(mp.land_m2(home, START_SEA_LEVEL), m2);
    // A 0.5 degree cell 1.5 degrees south of the equator is about 55.6 x 55.6 km.
    assert!((3_000_000_000..3_150_000_000).contains(&m2), "{m2}");
    let fed = feeds(NEAR_DENSITY, m2);
    assert_eq!(fed, NEAR_DENSITY * m2 / 100_000_000);
    // 19.83 per 100 km2 on about 3,090 km2: about 613 people.
    assert!((595 * ONE..625 * ONE).contains(&fed), "{fed}");
    let w = one_people(home, 300);
    assert_eq!(territory_m2(&w, 0), m2);
    assert_eq!(FOOD.food(&w, 0, w.year), fed / 300);
    // Food counts every cell of the territory, not just home (a break that read home only got past
    // the first version of this test).
    let mut w = w;
    let Event::Expanded { cell: c2, .. } = w.choose(0, Choice::Expand).unwrap() else {
        panic!("inland Kenya has free land");
    };
    let both = m2 + mp.land_m2(c2, START_SEA_LEVEL);
    assert_eq!(territory_m2(&w, 0), both);
    assert_eq!(FOOD.food(&w, 0, w.year), feeds(NEAR_DENSITY, both) / 300);
    println!("kenya cell: {m2} m2, feeds {} people", fed / ONE);
}

#[test]
fn land_area_follows_the_cells_land_share() {
    let mp = map();
    let sea_cell = cell_at(0, -30_000_000); // mid-Atlantic
    assert_eq!(mp.land_m2(sea_cell, START_SEA_LEVEL), 0);
    // Qesem Cave's own cell is mostly sea (sites.rs): part land, area by its share of points.
    let q = START_SITES.iter().find(|s| s.people == "qesem").unwrap();
    let c = cell_at(q.lat, q.lon);
    let (r, _) = row_col(c);
    let full = i128::from(mp.east_west_metres(r)) * i128::from(mp.north_south_metres());
    let pts = mp.land_points(c, START_SEA_LEVEL);
    assert!(pts > 0 && pts < 900 * ONE, "{pts}");
    assert_eq!(mp.land_m2(c, START_SEA_LEVEL), full * pts / (900 * ONE));
}

#[test]
fn start_sizes_give_food_security_just_over_one() {
    let w = start_world();
    for (i, p) in w.peoples.iter().enumerate() {
        let h = p.headcount();
        let f = FOOD.food(&w, p.id, w.year);
        assert!(h >= 30, "{}: {h}", START_SITES[i].people);
        assert!(
            f >= ONE && f < ONE + ONE / i128::from(h) + 1,
            "{}: F {f} at {h}",
            START_SITES[i].people
        );
        println!(
            "{:<18} home {:>6} start {h}",
            START_SITES[i].people, w.territories[i].home
        );
    }
    assert_eq!(
        FOOD.food(&one_people(kenya(0), 0), 0, 0),
        0,
        "nobody left: no food, no panic"
    );
}

#[test]
fn expand_takes_the_documented_cell_every_time() {
    let mut w = start_world();
    let mut grew = 0;
    for _round in 0..4 {
        for i in 0..w.peoples.len() {
            let id = u32::try_from(i).unwrap();
            let want = reference_expand(&w, i);
            let before = w.territories[i].cells.len();
            let ev = w.choose(id, Choice::Expand).unwrap();
            match want {
                Some(c) => {
                    assert_eq!(
                        ev,
                        Event::Expanded {
                            year: w.year,
                            people: id,
                            cell: c
                        }
                    );
                    assert_eq!(w.territories[i].cells.len(), before + 1);
                    assert!(w.territories[i].cells.binary_search(&c).is_ok());
                    grew += 1;
                }
                None => {
                    assert_eq!(
                        ev,
                        Event::ExpandBlocked {
                            year: w.year,
                            people: id
                        }
                    );
                    assert_eq!(w.territories[i].cells.len(), before);
                }
            }
            assert_land_rules(&w);
        }
    }
    assert!(grew > 30, "most peoples have land to take: {grew}");
}

#[test]
fn expand_and_split_stop_at_the_coast() {
    // Madagascar (the Mozambique Channel is deep): a people there runs out of land.
    let home = cell_at(-19_000_000, 46_700_000);
    let mut w = one_people(home, 400);
    let mut blocked_after = None;
    for n in 0..1_000 {
        if w.choose(0, Choice::Expand).unwrap()
            == (Event::ExpandBlocked {
                year: w.year,
                people: 0,
            })
        {
            blocked_after = Some(n);
            break;
        }
    }
    let n = blocked_after.expect("an island runs out of land");
    println!("madagascar: {n} cells taken before EXPAND was blocked");
    assert!(n > 50, "{n}");
    let held = w.clone();
    assert_eq!(
        w.choose(0, Choice::Expand).unwrap(),
        Event::ExpandBlocked {
            year: w.year,
            people: 0
        }
    );
    assert_eq!(
        w.choose(0, Choice::Split).unwrap(),
        Event::SplitBlocked {
            year: w.year,
            people: 0
        }
    );
    assert_eq!(w, held, "a blocked choice changes nothing");
    assert!(
        !w.peoples[0].split_blocked,
        "the automatic split's flag is not touched"
    );
    assert_land_rules(&w);
}

#[test]
fn split_by_choice_keeps_everyone_and_finds_land() {
    let mut w = start_world();
    let h = w.peoples[0].headcount();
    let next = w.next_people_id;
    let ev = w.choose(0, Choice::Split).unwrap();
    let Event::Split {
        year,
        from,
        new_people,
        home,
    } = ev
    else {
        panic!("{ev:?}");
    };
    assert_eq!((year, from, new_people), (w.year, 0, next));
    let i = usize::try_from(new_people).unwrap();
    assert_eq!(w.peoples[0].headcount() + w.peoples[i].headcount(), h);
    assert!(w.peoples[i].is_alive() && w.peoples[0].is_alive());
    assert_eq!(w.territories[i].cells, vec![home]);
    assert!(
        w.territories[0].cells.iter().any(|&c| map()
            .neighbours(c)
            .iter()
            .any(|&(n, _)| n == home && map().passable(c, n, w.sea_level))),
        "the new people's cell is a step from the old land"
    );
    assert_land_rules(&w);
    assert_eq!(World::from_bytes(&w.to_bytes()).unwrap(), w);

    // Too few to make two (one person): blocked, acts as HOLD.
    let mut one = one_people(kenya(0), 1);
    let held = one.clone();
    assert_eq!(
        one.choose(0, Choice::Split).unwrap(),
        Event::SplitBlocked {
            year: one.year,
            people: 0
        }
    );
    assert_eq!(one, held);

    // A band of 30 can split (error log #9: test the smallest size).
    let mut band = one_people(kenya(0), 30);
    let ev = band.choose(0, Choice::Split).unwrap();
    assert!(matches!(ev, Event::Split { .. }), "{ev:?}");
    assert_eq!(
        band.peoples[0].headcount() + band.peoples[1].headcount(),
        30
    );
}

#[test]
fn hold_changes_nothing_and_bad_ids_are_refused() {
    let mut w = start_world();
    let before = w.clone();
    assert_eq!(
        w.choose(3, Choice::Hold).unwrap(),
        Event::Held {
            year: w.year,
            people: 3
        }
    );
    assert_eq!(w, before);
    assert_eq!(
        w.choose(99, Choice::Hold),
        Err(WorldError::UnknownPeople(99))
    );
    let c = Constants::main_world();
    let mut m = World::new(
        vec![
            People::stationary(0, 300, &c),
            People::stationary(1, 200, &c),
        ],
        &[kenya(0), kenya(1)],
        c,
        START_SEA_LEVEL,
    )
    .unwrap();
    m.merge(0, 1).unwrap();
    assert_eq!(m.choose(1, Choice::Expand), Err(WorldError::PeopleGone(1)));
}

fn log_a() -> Vec<Input> {
    vec![
        Input::Choose {
            people: 0,
            choice: Choice::Expand,
        },
        Input::Choose {
            people: 1,
            choice: Choice::Split,
        },
        Input::Choose {
            people: 2,
            choice: Choice::Hold,
        },
        Input::Advance { years: 10 },
        Input::Choose {
            people: 0,
            choice: Choice::Expand,
        },
        Input::Choose {
            people: 3,
            choice: Choice::Expand,
        },
        Input::Advance { years: 7 },
    ]
}

#[test]
fn choices_replay_the_same_however_the_years_are_cut() {
    let start = start_world();
    let (a, ev_a) = replay(&start, &log_a(), &FOOD).unwrap();
    let cut = vec![
        Input::Choose {
            people: 0,
            choice: Choice::Expand,
        },
        Input::Choose {
            people: 1,
            choice: Choice::Split,
        },
        Input::Choose {
            people: 2,
            choice: Choice::Hold,
        },
        Input::Advance { years: 4 },
        Input::Advance { years: 6 },
        Input::Choose {
            people: 0,
            choice: Choice::Expand,
        },
        Input::Choose {
            people: 3,
            choice: Choice::Expand,
        },
        Input::Advance { years: 3 },
        Input::Advance { years: 4 },
    ];
    let (b, ev_b) = replay(&start, &cut, &FOOD).unwrap();
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(ev_a, ev_b);
    assert_eq!(World::from_bytes(&a.to_bytes()).unwrap(), a);
    assert_land_rules(&a);
    // The choices did something: people 0 holds three cells, people 1 split once.
    assert_eq!(a.territories[0].cells.len(), 3);
    assert!(
        ev_a.iter()
            .any(|e| matches!(e, Event::Split { from: 1, .. }))
    );
}

#[test]
fn land_food_moves_a_band_toward_what_its_land_feeds() {
    // Error log #9: the smallest size. A band of 30 on a cell that feeds ~613 grows toward it.
    let (w, _) = replay(
        &one_people(kenya(0), 30),
        &[Input::Advance { years: 400 }],
        &FOOD,
    )
    .unwrap();
    let h = w.peoples[0].headcount();
    println!("band of 30 after 400 years on one kenya cell: {h}");
    assert!(w.peoples[0].is_alive());
    assert!((450..=750).contains(&h), "{h}");
}

#[test]
fn expand_never_crosses_a_wet_strait() {
    // A people on one bank of a strait that is wet at the start, every other land cell around it held
    // by neighbours: the only walkable cell left is across the water, so EXPAND is blocked. (A break
    // that checked "walkable" instead of "passable" got past the first version of these tests.)
    let mp = map();
    let sea = START_SEA_LEVEL;
    let (strait, a, b) = mp
        .straits()
        .iter()
        .filter(|s| !s.dry(sea))
        .find_map(|s| {
            s.cuts
                .iter()
                .find(|&&(a, b)| mp.walkable(a, sea) && mp.walkable(b, sea))
                .map(|&(a, b)| (s.name.clone(), a, b))
        })
        .expect("some wet strait has walkable land on both banks");
    println!("strait {strait}: {a} | {b}");
    let mut homes = vec![a];
    for (n, _) in mp.neighbours(a) {
        if n != b && mp.walkable(n, sea) {
            homes.push(n);
        }
    }
    let c = Constants::main_world();
    let peoples = (0..homes.len())
        .map(|i| People::stationary(u32::try_from(i).unwrap(), 100, &c))
        .collect();
    let mut w = World::new(peoples, &homes, c, sea).unwrap();
    assert!(!mp.passable(a, b, sea), "the strait cuts the step");
    assert_eq!(
        w.choose(0, Choice::Expand).unwrap(),
        Event::ExpandBlocked {
            year: w.year,
            people: 0
        }
    );
    assert_eq!(w.territories[0].cells, vec![a]);
}
