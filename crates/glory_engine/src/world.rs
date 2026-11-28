//! The world: its peoples, where they live, its year, its sea level and its constants. Laws turn logged
//! inputs into events.

use crate::START_YEAR;
use crate::map::{CELLS, COLS, MAP_FILE_SHA256, map, row_col};
use crate::people::{self, Constants, MAX_AGE, People};
use crate::siler::Siler;
use std::collections::BTreeSet;

/// Where a people's food security comes from. The real food law (climate -> plants and game per cell)
/// comes in step 6; it reads the people's territory from `world.territories`. Until then worlds are
/// driven by a stand-in that is public data.
pub trait FoodLaw {
    fn food(&self, world: &World, people: u32, year: i64) -> i128;
}

/// Stand-in food law: every people has the same food security every year. Public, fixed data.
pub struct FlatFood(pub i128);

impl FoodLaw for FlatFood {
    fn food(&self, _world: &World, _people: u32, _year: i64) -> i128 {
        self.0
    }
}

/// Where a people lives: a home cell and every cell it holds (sorted, unique, one piece).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Territory {
    pub home: u32,
    pub cells: Vec<u32>,
}

/// What the laws did: happenings only. Births and deaths are running totals in each people's state
/// (step 5, 28 Nov: the per-year event is gone; replay the log for any year's numbers).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Split {
        year: i64,
        from: u32,
        new_people: u32,
        home: u32,
    },
    /// Over the split size with no free land next to it; logged once when it starts.
    SplitBlocked {
        year: i64,
        people: u32,
    },
    Merged {
        year: i64,
        into: u32,
        from: u32,
    },
    Extinct {
        year: i64,
        people: u32,
    },
    /// A leader chose EXPAND and the people took this cell.
    Expanded {
        year: i64,
        people: u32,
        cell: u32,
    },
    /// A leader chose EXPAND with no free walkable cell next to the land: acts as HOLD.
    ExpandBlocked {
        year: i64,
        people: u32,
    },
    /// A leader chose HOLD.
    Held {
        year: i64,
        people: u32,
    },
}

/// A leader's menu each update (his yes, 28 Nov). The AI's reply reaches the engine only as one of these.
/// SPLIT by choice logs `Split` or, with no free land or too few people to make two, `SplitBlocked`
/// (every time; the automatic split's once-only flag is not touched) and acts as HOLD.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Expand,
    Split,
    Hold,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    UnknownPeople(u32),
    /// Died out or merged away.
    PeopleGone(u32),
    /// A people cannot merge with itself.
    SamePeople(u32),
    /// Peoples merge only when their land touches.
    NotTouching {
        into: u32,
        from: u32,
    },
    /// A home must be walkable land.
    NotLand(u32),
    /// A cell belongs to one people at most.
    CellTaken(u32),
    /// One home per people.
    BadHomes,
    BadBytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub year: i64,
    /// Fixed-point metres against today's sea. Step 6's ice law moves it; until then it holds.
    pub sea_level: i128,
    pub peoples: Vec<People>,
    /// One per people, same order.
    pub territories: Vec<Territory>,
    pub constants: Constants,
    pub next_people_id: u32,
}

/// Snapshot format: these 4 bytes, then a little-endian u16 version.
const MAGIC: &[u8; 4] = b"GLWD";
/// v3 (28 Nov 2026, step 5): the map's fingerprint, the sea level, territories, the merged flag,
/// running birth and death totals and the split-blocked flag. v1 and v2 are retired (never published).
const SNAPSHOT_VERSION: u16 = 3;

fn map_fingerprint() -> [u8; 32] {
    let mut out = [0u8; 32];
    for (i, slot) in out.iter_mut().enumerate() {
        *slot = u8::from_str_radix(&MAP_FILE_SHA256[2 * i..2 * i + 2], 16).expect("hex");
    }
    out
}

impl World {
    /// A world at `START_YEAR`: people `i` (ids must be 0..n in order) lives in the one cell `homes[i]`.
    /// Every home must be walkable at `sea_level` and no two may share a cell.
    pub fn new(
        peoples: Vec<People>,
        homes: &[u32],
        constants: Constants,
        sea_level: i128,
    ) -> Result<World, WorldError> {
        if homes.len() != peoples.len() {
            return Err(WorldError::BadHomes);
        }
        let mut taken = BTreeSet::new();
        for (i, (p, &h)) in peoples.iter().zip(homes).enumerate() {
            assert_eq!(
                usize::try_from(p.id).ok(),
                Some(i),
                "people ids must be 0..n in order"
            );
            if h >= CELLS || !map().walkable(h, sea_level) {
                return Err(WorldError::NotLand(h));
            }
            if !taken.insert(h) {
                return Err(WorldError::CellTaken(h));
            }
        }
        let next_people_id = u32::try_from(peoples.len()).expect("fewer than 2^32 peoples");
        let territories = homes
            .iter()
            .map(|&h| Territory {
                home: h,
                cells: vec![h],
            })
            .collect();
        Ok(World {
            year: START_YEAR,
            sea_level,
            peoples,
            territories,
            constants,
            next_people_id,
        })
    }

    /// Run the laws for `years` world years, one year at a time.
    ///
    /// Each year: every people's food is read from the state at the start of the year; then the
    /// peoples step in id order (a people that dies out frees its land); then any people above the
    /// split size splits, in id order, new ids handed out in that order. The new people takes one cell:
    /// the first free walkable neighbour, by (distance, cell id), of the parent's home, then of the
    /// parent's other cells in id order. With none, the split waits (logged once when it starts).
    pub fn advance_years(&mut self, years: u32, food: &dyn FoodLaw) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..years {
            let year = self.year;
            let foods: Vec<i128> = self
                .peoples
                .iter()
                .map(|p| {
                    if p.is_alive() {
                        food.food(self, p.id, year)
                    } else {
                        0
                    }
                })
                .collect();
            for ((p, t), f) in self
                .peoples
                .iter_mut()
                .zip(self.territories.iter_mut())
                .zip(foods)
            {
                if !p.is_alive() {
                    continue;
                }
                let out = p.step_year(f, &self.constants);
                if out.went_extinct {
                    t.cells.clear();
                    events.push(Event::Extinct { year, people: p.id });
                }
            }
            let before_splits = self.peoples.len();
            for i in 0..before_splits {
                let p = &self.peoples[i];
                if !p.is_alive() || p.headcount() <= self.constants.split_at {
                    continue;
                }
                let Some(cell) = self.free_cell_next_to(i) else {
                    if !self.peoples[i].split_blocked {
                        self.peoples[i].split_blocked = true;
                        events.push(Event::SplitBlocked {
                            year,
                            people: self.peoples[i].id,
                        });
                    }
                    continue;
                };
                let (keep, new) = people::split(&self.peoples[i], self.next_people_id);
                events.push(self.found(i, keep, new, cell, year));
            }
            self.year += 1;
        }
        events
    }

    /// Apply one leader's choice for people `id` now (before the update's years run).
    ///
    /// EXPAND takes the free cell next to the territory (a passable step from one of its cells) with
    /// the most land points at this sea level, then the nearest to the home cell, then the lowest id.
    /// Nearest = smallest (rows apart x cell height)^2 + (columns apart, the short way round, x the
    /// home row's cell width)^2. SPLIT is the existing split (every age cell halved, the new people
    /// on the split rule's cell). HOLD changes nothing.
    pub fn choose(&mut self, id: u32, choice: Choice) -> Result<Event, WorldError> {
        let i = self.living_index(id)?;
        let year = self.year;
        Ok(match choice {
            Choice::Hold => Event::Held { year, people: id },
            Choice::Expand => match self.expand_cell(i) {
                None => Event::ExpandBlocked { year, people: id },
                Some(c) => {
                    let cells = &mut self.territories[i].cells;
                    let at = cells.binary_search(&c).unwrap_err();
                    cells.insert(at, c);
                    Event::Expanded {
                        year,
                        people: id,
                        cell: c,
                    }
                }
            },
            Choice::Split => {
                let (keep, new) = people::split(&self.peoples[i], self.next_people_id);
                match self.free_cell_next_to(i) {
                    Some(cell) if new.headcount() > 0 => self.found(i, keep, new, cell, year),
                    _ => Event::SplitBlocked { year, people: id },
                }
            }
        })
    }

    /// A split lands: people `i` becomes `keep`, `new` takes the next id and the one cell `cell`.
    fn found(&mut self, i: usize, mut keep: People, new: People, cell: u32, year: i64) -> Event {
        let new_id = self.next_people_id;
        debug_assert_eq!(new.id, new_id);
        self.next_people_id += 1;
        keep.split_blocked = false;
        let ev = Event::Split {
            year,
            from: keep.id,
            new_people: new_id,
            home: cell,
        };
        self.peoples[i] = keep;
        self.peoples.push(new);
        self.territories.push(Territory {
            home: cell,
            cells: vec![cell],
        });
        ev
    }

    /// EXPAND's cell for people at index `i` (the rule is on `choose`).
    fn expand_cell(&self, i: usize) -> Option<u32> {
        let mp = map();
        let taken = self.taken();
        let t = &self.territories[i];
        let (hr, hc) = row_col(t.home);
        let ns = i128::from(mp.north_south_metres());
        let ew = i128::from(mp.east_west_metres(hr));
        let mut best: Option<(i128, i128, u32)> = None;
        for &from in &t.cells {
            for (n, _) in mp.neighbours(from) {
                if taken.contains(&n) || !mp.passable(from, n, self.sea_level) {
                    continue;
                }
                let (r, c) = row_col(n);
                let dy = i128::from(r.abs_diff(hr)) * ns;
                let cols = c.abs_diff(hc);
                let dx = i128::from(cols.min(COLS - cols)) * ew;
                let key = (-mp.land_points(n, self.sea_level), dy * dy + dx * dx, n);
                if best.is_none_or(|b| key < b) {
                    best = Some(key);
                }
            }
        }
        best.map(|k| k.2)
    }

    /// Every cell held by any people.
    fn taken(&self) -> BTreeSet<u32> {
        self.territories
            .iter()
            .flat_map(|t| t.cells.iter().copied())
            .collect()
    }

    /// The split rule's cell for people at index `i`, if any.
    fn free_cell_next_to(&self, i: usize) -> Option<u32> {
        let mp = map();
        let taken = self.taken();
        let t = &self.territories[i];
        let order = std::iter::once(t.home).chain(t.cells.iter().copied().filter(|&c| c != t.home));
        for from in order {
            for (n, _) in mp.neighbours(from) {
                if !taken.contains(&n) && mp.passable(from, n, self.sea_level) {
                    return Some(n);
                }
            }
        }
        None
    }

    /// Merge people `from` into people `into` (a choice the AI people make when peoples meet). Their
    /// land must touch: some cell of one is a passable step from some cell of the other. `from` keeps
    /// its id slot, emptied and marked merged, so ids never move.
    pub fn merge(&mut self, into: u32, from: u32) -> Result<Event, WorldError> {
        if into == from {
            return Err(WorldError::SamePeople(into));
        }
        let a = self.living_index(into)?;
        let b = self.living_index(from)?;
        let mp = map();
        let touching = self.territories[a].cells.iter().any(|&c| {
            mp.neighbours(c).iter().any(|&(n, _)| {
                self.territories[b].cells.binary_search(&n).is_ok()
                    && mp.passable(c, n, self.sea_level)
            })
        });
        if !touching {
            return Err(WorldError::NotTouching { into, from });
        }
        self.peoples[a] = people::merge(&self.peoples[a], &self.peoples[b]);
        self.peoples[a].split_blocked = false;
        let moved = std::mem::take(&mut self.territories[b].cells);
        let mut cells = std::mem::take(&mut self.territories[a].cells);
        cells.extend(moved);
        cells.sort_unstable();
        self.territories[a].cells = cells;
        let gone = &mut self.peoples[b];
        gone.females = [0; MAX_AGE];
        gone.males = [0; MAX_AGE];
        gone.birth_carry = 0;
        gone.death_carry = 0;
        gone.girl_carry = 0;
        gone.split_blocked = false;
        gone.merged_into = Some(into);
        Ok(Event::Merged {
            year: self.year,
            into,
            from,
        })
    }

    fn living_index(&self, id: u32) -> Result<usize, WorldError> {
        let i = usize::try_from(id).map_err(|_| WorldError::UnknownPeople(id))?;
        match self.peoples.get(i) {
            None => Err(WorldError::UnknownPeople(id)),
            Some(p) if !p.is_alive() => Err(WorldError::PeopleGone(id)),
            Some(_) => Ok(i),
        }
    }

    /// Total headcount across living peoples.
    pub fn headcount(&self) -> u64 {
        self.peoples.iter().map(People::headcount).sum()
    }

    /// Exact bytes of the whole state (the snapshot format). All numbers little-endian:
    /// magic "GLWD", u16 version, the map file's SHA-256 (32 bytes), i64 year, u32 next id, i128 sea
    /// level, the constants (Siler a1 b1 a2 a3 b3, tfr, birth and hunger exponents as i128; split_at
    /// u64; birth ages u32 u32), u32 people count, then per people: u32 id, u8 extinct, u8 merged (0/1)
    /// and u32 merged-into id (0 when not merged), u8 split blocked, u64 births total, u64 deaths total,
    /// i128 birth and death carries, u64 girl carry, 100 u64 females, 100 u64 males, u32 home cell,
    /// u32 cell count, u32 per cell.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(214 + self.peoples.len() * (80 + 16 * MAX_AGE));
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        b.extend_from_slice(&map_fingerprint());
        b.extend_from_slice(&self.year.to_le_bytes());
        b.extend_from_slice(&self.next_people_id.to_le_bytes());
        b.extend_from_slice(&self.sea_level.to_le_bytes());
        let c = &self.constants;
        let s = &c.siler;
        for v in [
            s.a1,
            s.b1,
            s.a2,
            s.a3,
            s.b3,
            c.tfr,
            c.birth_food_exp,
            c.hunger_exp,
        ] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&c.split_at.to_le_bytes());
        b.extend_from_slice(&c.first_birth_age.to_le_bytes());
        b.extend_from_slice(&c.last_birth_age.to_le_bytes());
        let n = u32::try_from(self.peoples.len()).expect("fewer than 2^32 peoples");
        b.extend_from_slice(&n.to_le_bytes());
        for (p, t) in self.peoples.iter().zip(&self.territories) {
            b.extend_from_slice(&p.id.to_le_bytes());
            b.push(u8::from(p.extinct));
            b.push(u8::from(p.merged_into.is_some()));
            b.extend_from_slice(&p.merged_into.unwrap_or(0).to_le_bytes());
            b.push(u8::from(p.split_blocked));
            b.extend_from_slice(&p.births_total.to_le_bytes());
            b.extend_from_slice(&p.deaths_total.to_le_bytes());
            b.extend_from_slice(&p.birth_carry.to_le_bytes());
            b.extend_from_slice(&p.death_carry.to_le_bytes());
            b.extend_from_slice(&p.girl_carry.to_le_bytes());
            for v in p.females.iter().chain(p.males.iter()) {
                b.extend_from_slice(&v.to_le_bytes());
            }
            b.extend_from_slice(&t.home.to_le_bytes());
            let k = u32::try_from(t.cells.len()).expect("fewer than 2^32 cells");
            b.extend_from_slice(&k.to_le_bytes());
            for c in &t.cells {
                b.extend_from_slice(&c.to_le_bytes());
            }
        }
        b
    }

    /// Read a snapshot back. Refuses anything that is not exactly what `to_bytes` writes, a snapshot
    /// made on another map, and territories that break the rules (unsorted, shared, off the grid).
    pub fn from_bytes(bytes: &[u8]) -> Result<World, WorldError> {
        let mut r = Reader { bytes, at: 0 };
        if r.take::<4>()? != *MAGIC || u16::from_le_bytes(r.take()?) != SNAPSHOT_VERSION {
            return Err(WorldError::BadBytes);
        }
        if r.take::<32>()? != map_fingerprint() {
            return Err(WorldError::BadBytes);
        }
        let year = i64::from_le_bytes(r.take()?);
        let next_people_id = u32::from_le_bytes(r.take()?);
        let sea_level = i128::from_le_bytes(r.take()?);
        let mut v = [0i128; 8];
        for slot in &mut v {
            *slot = i128::from_le_bytes(r.take()?);
        }
        let constants = Constants {
            siler: Siler {
                a1: v[0],
                b1: v[1],
                a2: v[2],
                a3: v[3],
                b3: v[4],
            },
            tfr: v[5],
            birth_food_exp: v[6],
            hunger_exp: v[7],
            split_at: u64::from_le_bytes(r.take()?),
            first_birth_age: u32::from_le_bytes(r.take()?),
            last_birth_age: u32::from_le_bytes(r.take()?),
        };
        let n = u32::from_le_bytes(r.take()?);
        let flag = |b: u8| match b {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(WorldError::BadBytes),
        };
        let mut peoples = Vec::new();
        let mut territories = Vec::new();
        let mut taken = BTreeSet::new();
        for i in 0..n {
            let id = u32::from_le_bytes(r.take()?);
            let extinct = flag(r.take::<1>()?[0])?;
            let merged = flag(r.take::<1>()?[0])?;
            let into = u32::from_le_bytes(r.take()?);
            let split_blocked = flag(r.take::<1>()?[0])?;
            let births_total = u64::from_le_bytes(r.take()?);
            let deaths_total = u64::from_le_bytes(r.take()?);
            let birth_carry = i128::from_le_bytes(r.take()?);
            let death_carry = i128::from_le_bytes(r.take()?);
            let girl_carry = u64::from_le_bytes(r.take()?);
            let mut females = [0u64; MAX_AGE];
            let mut males = [0u64; MAX_AGE];
            for slot in females.iter_mut().chain(males.iter_mut()) {
                *slot = u64::from_le_bytes(r.take()?);
            }
            let home = u32::from_le_bytes(r.take()?);
            let k = u32::from_le_bytes(r.take()?);
            let mut cells = Vec::new();
            for _ in 0..k {
                cells.push(u32::from_le_bytes(r.take()?));
            }
            let alive = !extinct && !merged;
            let cells_ok = cells.windows(2).all(|w| w[0] < w[1])
                && cells.iter().all(|&c| c < CELLS && taken.insert(c))
                && if alive {
                    cells.binary_search(&home).is_ok()
                } else {
                    cells.is_empty()
                };
            if id != i || (!merged && into != 0) || (extinct && merged) || !cells_ok {
                return Err(WorldError::BadBytes);
            }
            peoples.push(People {
                id,
                females,
                males,
                birth_carry,
                death_carry,
                girl_carry,
                extinct,
                merged_into: merged.then_some(into),
                births_total,
                deaths_total,
                split_blocked,
            });
            territories.push(Territory { home, cells });
        }
        if r.at != bytes.len() || next_people_id < n {
            return Err(WorldError::BadBytes);
        }
        Ok(World {
            year,
            sea_level,
            peoples,
            territories,
            constants,
            next_people_id,
        })
    }

    /// SHA-256 (`glory_math::sha256`) of `to_bytes()`: the state fingerprint suppliers sign and the
    /// feed stores.
    pub fn state_hash(&self) -> [u8; 32] {
        glory_math::sha256(&self.to_bytes())
    }
}

/// Reads fixed-size pieces off the front of a snapshot; running short is `BadBytes`.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], WorldError> {
        let end = self.at.checked_add(N).ok_or(WorldError::BadBytes)?;
        let chunk = self.bytes.get(self.at..end).ok_or(WorldError::BadBytes)?;
        self.at = end;
        chunk.try_into().map_err(|_| WorldError::BadBytes)
    }
}
