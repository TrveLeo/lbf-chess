//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::Material;
use crate::game::Game;
use crate::ordering::GenerationOrder;
use crate::search::{Limits, Report, search};

pub fn think(
    game: &mut Game,
    limits: &Limits,
    stop: &AtomicBool,
    on_step: impl FnMut(&Report),
) -> Report {
    search(game, limits, &Material, &GenerationOrder, stop, on_step)
}
