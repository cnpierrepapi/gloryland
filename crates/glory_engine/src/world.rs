//! The world: its peoples, its year and its constants. Laws turn logged inputs into events.

use crate::START_YEAR;
use crate::people::{self, Constants, MAX_AGE, People};
use crate::siler::Siler;

/// Where a people's food security comes from. The real food law (climate -> plants and game) comes
/// in a later session; until then worlds are driven by a stand-in that is public data.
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

/// What the laws did. Every event carries the world year it happened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Year {
        year: i64,
        people: u32,
        births: u64,
        deaths: u64,
    },
    Split {
        year: i64,
        from: u32,
        new_people: u32,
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
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    UnknownPeople(u32),
    PeopleExtinct(u32),
    /// A people cannot merge with itself.
    SamePeople(u32),
    BadBytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub year: i64,
    pub peoples: Vec<People>,
    pub constants: Constants,
    pub next_people_id: u32,
}

/// Snapshot format: these 4 bytes, then a little-endian u16 version.
const MAGIC: &[u8; 4] = b"GLWD";
/// v2 (28 Nov 2026): adds each people's girl carry. v1 is retired (nothing was ever published in it).
const SNAPSHOT_VERSION: u16 = 2;

impl World {
    /// A world at `START_YEAR` with these peoples (ids must be 0..n in order).
    pub fn new(peoples: Vec<People>, constants: Constants) -> World {
        for (i, p) in peoples.iter().enumerate() {
            assert_eq!(
                usize::try_from(p.id).ok(),
                Some(i),
                "people ids must be 0..n in order"
            );
        }
        let next_people_id = u32::try_from(peoples.len()).expect("fewer than 2^32 peoples");
        World {
            year: START_YEAR,
            peoples,
            constants,
            next_people_id,
        }
    }

    /// Run the laws for `years` world years, one year at a time.
    ///
    /// Each year: every people's food is read from the state at the start of the year; then the
    /// peoples step in id order; then any people above the split threshold splits (in id order, new
    /// ids handed out in that order); then the year ends. Merged and extinct peoples do nothing.
    pub fn advance_years(&mut self, years: u32, food: &dyn FoodLaw) -> Vec<Event> {
        let mut events = Vec::new();
        for _ in 0..years {
            let year = self.year;
            let foods: Vec<i128> = self
                .peoples
                .iter()
                .map(|p| {
                    if p.extinct {
                        0
                    } else {
                        food.food(self, p.id, year)
                    }
                })
                .collect();
            for (p, f) in self.peoples.iter_mut().zip(foods) {
                if p.extinct {
                    continue;
                }
                let out = p.step_year(f, &self.constants);
                events.push(Event::Year {
                    year,
                    people: p.id,
                    births: out.births,
                    deaths: out.deaths,
                });
                if out.went_extinct {
                    events.push(Event::Extinct { year, people: p.id });
                }
            }
            let before_splits = self.peoples.len();
            for i in 0..before_splits {
                let p = &self.peoples[i];
                if p.extinct || p.headcount() <= self.constants.split_at {
                    continue;
                }
                let new_id = self.next_people_id;
                self.next_people_id += 1;
                let (keep, new) = people::split(p, new_id);
                events.push(Event::Split {
                    year,
                    from: keep.id,
                    new_people: new_id,
                });
                self.peoples[i] = keep;
                self.peoples.push(new);
            }
            self.year += 1;
        }
        events
    }

    /// Merge people `from` into people `into` (a choice the AI people make when peoples meet).
    /// `from` keeps its id slot, emptied and marked as gone, so ids never move.
    pub fn merge(&mut self, into: u32, from: u32) -> Result<Event, WorldError> {
        if into == from {
            return Err(WorldError::SamePeople(into));
        }
        let a = self.living_index(into)?;
        let b = self.living_index(from)?;
        self.peoples[a] = people::merge(&self.peoples[a], &self.peoples[b]);
        let gone = &mut self.peoples[b];
        gone.females = [0; MAX_AGE];
        gone.males = [0; MAX_AGE];
        gone.birth_carry = 0;
        gone.death_carry = 0;
        gone.girl_carry = 0;
        gone.extinct = true;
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
            Some(p) if p.extinct => Err(WorldError::PeopleExtinct(id)),
            Some(_) => Ok(i),
        }
    }

    /// Total headcount across living peoples.
    pub fn headcount(&self) -> u64 {
        self.peoples.iter().map(People::headcount).sum()
    }

    /// Exact bytes of the whole state (the snapshot format). All numbers little-endian:
    /// magic "GLWD", u16 version, i64 year, u32 next id, the constants (Siler a1 b1 a2 a3 b3, tfr,
    /// birth and hunger exponents as i128; split_at u64; birth ages u32 u32), u32 people count, then
    /// per people: u32 id, u8 extinct, i128 birth and death carries, u64 girl carry, 100 u64 females,
    /// 100 u64 males.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut b = Vec::with_capacity(166 + self.peoples.len() * (45 + 16 * MAX_AGE));
        b.extend_from_slice(MAGIC);
        b.extend_from_slice(&SNAPSHOT_VERSION.to_le_bytes());
        b.extend_from_slice(&self.year.to_le_bytes());
        b.extend_from_slice(&self.next_people_id.to_le_bytes());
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
        for p in &self.peoples {
            b.extend_from_slice(&p.id.to_le_bytes());
            b.push(u8::from(p.extinct));
            b.extend_from_slice(&p.birth_carry.to_le_bytes());
            b.extend_from_slice(&p.death_carry.to_le_bytes());
            b.extend_from_slice(&p.girl_carry.to_le_bytes());
            for v in p.females.iter().chain(p.males.iter()) {
                b.extend_from_slice(&v.to_le_bytes());
            }
        }
        b
    }

    /// Read a snapshot back. Refuses anything that is not exactly what `to_bytes` writes.
    pub fn from_bytes(bytes: &[u8]) -> Result<World, WorldError> {
        let mut r = Reader { bytes, at: 0 };
        if r.take::<4>()? != *MAGIC || u16::from_le_bytes(r.take()?) != SNAPSHOT_VERSION {
            return Err(WorldError::BadBytes);
        }
        let year = i64::from_le_bytes(r.take()?);
        let next_people_id = u32::from_le_bytes(r.take()?);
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
        let mut peoples = Vec::new();
        for i in 0..n {
            let id = u32::from_le_bytes(r.take()?);
            let extinct = match r.take::<1>()?[0] {
                0 => false,
                1 => true,
                _ => return Err(WorldError::BadBytes),
            };
            let birth_carry = i128::from_le_bytes(r.take()?);
            let death_carry = i128::from_le_bytes(r.take()?);
            let girl_carry = u64::from_le_bytes(r.take()?);
            let mut females = [0u64; MAX_AGE];
            let mut males = [0u64; MAX_AGE];
            for slot in females.iter_mut().chain(males.iter_mut()) {
                *slot = u64::from_le_bytes(r.take()?);
            }
            if id != i {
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
            });
        }
        if r.at != bytes.len() || next_people_id < n {
            return Err(WorldError::BadBytes);
        }
        Ok(World {
            year,
            peoples,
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
