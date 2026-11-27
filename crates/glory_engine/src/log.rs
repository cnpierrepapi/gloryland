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
    let mut world = start.clone();
    let events = apply(&mut world, inputs, food)?;
    Ok((world, events))
}

/// Rebuild from a snapshot (`World::to_bytes`) and the inputs logged after it.
pub fn replay_from_snapshot(
    snapshot: &[u8],
    inputs_after: &[Input],
    food: &dyn FoodLaw,
) -> Result<(World, Vec<Event>), WorldError> {
    let mut world = World::from_bytes(snapshot)?;
    let events = apply(&mut world, inputs_after, food)?;
    Ok((world, events))
}

/// Apply inputs in order. A refused input stops the replay: a log that contains one is invalid.
fn apply(
    world: &mut World,
    inputs: &[Input],
    food: &dyn FoodLaw,
) -> Result<Vec<Event>, WorldError> {
    let mut events = Vec::new();
    for input in inputs {
        match *input {
            Input::Advance { years } => events.extend(world.advance_years(years, food)),
            Input::Merge { into, from } => events.push(world.merge(into, from)?),
        }
    }
    Ok(events)
}
