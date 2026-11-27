//! The move list (PLAN section 6): the logged inputs that drive a world. Laws are pure, so the start
//! state plus this list rebuilds any moment. AI decisions join this list in a later session.

use crate::world::{Event, FoodLaw, World, WorldError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Input {
    /// The clock: run this many world years.
    Advance { years: u32 },
    /// Two peoples become one (chosen by their AI people when they meet).
    Merge { into: u32, from: u32 },
}

/// Replay `inputs` on a copy of `start`. Returns the world and every event, in order.
pub fn replay(
    start: &World,
    inputs: &[Input],
    food: &dyn FoodLaw,
) -> Result<(World, Vec<Event>), WorldError> {
    unimplemented!("task 2")
}

/// Rebuild from a snapshot (`World::to_bytes`) and the inputs logged after it.
pub fn replay_from_snapshot(
    snapshot: &[u8],
    inputs_after: &[Input],
    food: &dyn FoodLaw,
) -> Result<(World, Vec<Event>), WorldError> {
    unimplemented!("task 2")
}
