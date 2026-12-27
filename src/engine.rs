//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::PieceSquares;
use crate::game::Game;
use crate::ordering::CapturesFirst;
use crate::search::{Limits, Report, search};

pub fn think(
    game: &mut Game,
    limits: &Limits,
    stop: &AtomicBool,
    on_step: impl FnMut(&Report),
) -> Report {
    search(game, limits, &PieceSquares, &CapturesFirst, stop, on_step)
}
