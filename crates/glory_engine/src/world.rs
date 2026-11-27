//! The world: its peoples, its year and its constants. Laws turn logged inputs into events.

use crate::people::{Constants, People};

/// Where a people's food security comes from. The real food law (climate -> plants and game) comes
/// in a later session; until then worlds are driven by a stand-in that is public data.
pub trait FoodLaw {
    fn food(&self, world: &World, people: u32, year: i64) -> i128;
}

/// Stand-in food law: every people has the same food security every year. Public, fixed data.
pub struct FlatFood(pub i128);

impl FoodLaw for FlatFood {
    fn food(&self, world: &World, people: u32, year: i64) -> i128 {
        self.0
    }
}

/// What the laws did. Every event carries the world year it happened in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Year { year: i64, people: u32, births: u64, deaths: u64 },
    Split { year: i64, from: u32, new_people: u32 },
    Merged { year: i64, into: u32, from: u32 },
    Extinct { year: i64, people: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorldError {
    UnknownPeople(u32),
    PeopleExtinct(u32),
    BadBytes,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct World {
    pub year: i64,
    pub peoples: Vec<People>,
    pub constants: Constants,
    pub next_people_id: u32,
}

impl World {
    /// A world at `START_YEAR` with these peoples (ids must be 0..n in order).
    pub fn new(peoples: Vec<People>, constants: Constants) -> World {
        unimplemented!("task 2")
    }

    /// Run the laws for `years` world years, one year at a time.
    pub fn advance_years(&mut self, years: u32, food: &dyn FoodLaw) -> Vec<Event> {
        unimplemented!("task 2")
    }

    /// Merge people `from` into people `into` (a choice the AI people make when peoples meet).
    pub fn merge(&mut self, into: u32, from: u32) -> Result<Event, WorldError> {
        unimplemented!("task 2")
    }

    /// Total headcount across living peoples.
    pub fn headcount(&self) -> u64 {
        unimplemented!("task 2")
    }

    /// Exact bytes of the whole state (the snapshot format).
    pub fn to_bytes(&self) -> Vec<u8> {
        unimplemented!("task 2")
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<World, WorldError> {
        unimplemented!("task 2")
    }

    /// SHA-256 (`glory_math::sha256`) of `to_bytes()`: the state fingerprint suppliers sign and the
    /// feed stores.
    pub fn state_hash(&self) -> [u8; 32] {
        unimplemented!("task 2")
    }
}
