//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::Material;
use crate::game::Game;
use crate::ordering::GenerationOrder;
use crate::search::{Report, search};

/// Depth used when the caller does not ask for one.
pub const DEFAULT_DEPTH: u32 = 4;

pub fn think(game: &mut Game, depth: u32, stop: &AtomicBool) -> Report {
    search(game, depth, &Material, &GenerationOrder, stop)
}
