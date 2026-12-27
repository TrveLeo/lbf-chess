//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::PieceSquares;
use crate::game::Game;
use crate::ordering::CapturesFirst;
use crate::search::{Limits, Report, search};
use crate::table::Table;

/// Memory for the transposition table, in megabytes, unless told otherwise.
pub const DEFAULT_HASH: usize = 16;

pub fn think(
    game: &mut Game,
    limits: &Limits,
    table: &mut Table,
    stop: &AtomicBool,
    on_step: impl FnMut(&Report),
) -> Report {
    search(
        game,
        limits,
        &PieceSquares,
        &CapturesFirst,
        table,
        stop,
        on_step,
    )
}
