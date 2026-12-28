//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::PieceSquares;
use crate::game::Game;
use crate::ordering::{CapturesFirst, Learning, MoveOrdering};
use crate::search::{Limits, Report, search};
use crate::table::Table;

/// Memory for the transposition table, in megabytes, unless told otherwise.
pub const DEFAULT_HASH: usize = 16;

/// Techniques that can be switched on and off. The default has on only those
/// that passed their experiment, so it is the current version of the engine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Techniques {
    /// Try first the quiet moves that worked at the same distance from the root.
    pub killers: bool,
    /// Sort the quiet moves by how often they worked during this search.
    pub history: bool,
}

impl Default for Techniques {
    fn default() -> Techniques {
        Techniques {
            history: true,
            ..Techniques::NONE
        }
    }
}

impl Techniques {
    pub const NAMES: [&str; 2] = ["Killers", "History"];

    /// The baseline, version 1.0.0.
    pub const NONE: Techniques = Techniques {
        killers: false,
        history: false,
    };

    /// The switch with this name, ignoring case.
    pub fn switch(&mut self, name: &str) -> Option<&mut bool> {
        match name.to_ascii_lowercase().as_str() {
            "killers" => Some(&mut self.killers),
            "history" => Some(&mut self.history),
            _ => None,
        }
    }
}

pub fn think(
    game: &mut Game,
    limits: &Limits,
    techniques: Techniques,
    table: &mut Table,
    stop: &AtomicBool,
    on_step: impl FnMut(&Report),
) -> Report {
    // What an ordering learns lasts for one search only.
    match (techniques.killers, techniques.history) {
        (false, false) => run(game, limits, CapturesFirst, table, stop, on_step),
        (true, false) => run(
            game,
            limits,
            Learning::<true, false>::new(),
            table,
            stop,
            on_step,
        ),
        (false, true) => run(
            game,
            limits,
            Learning::<false, true>::new(),
            table,
            stop,
            on_step,
        ),
        (true, true) => run(
            game,
            limits,
            Learning::<true, true>::new(),
            table,
            stop,
            on_step,
        ),
    }
}

fn run(
    game: &mut Game,
    limits: &Limits,
    mut ordering: impl MoveOrdering,
    table: &mut Table,
    stop: &AtomicBool,
    on_step: impl FnMut(&Report),
) -> Report {
    search(
        game,
        limits,
        &PieceSquares,
        &mut ordering,
        table,
        stop,
        on_step,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn techniques_are_switched_by_name() {
        let mut techniques = Techniques::NONE;
        *techniques.switch("killers").unwrap() = true;
        assert!(techniques.killers && !techniques.history);
        *techniques.switch("History").unwrap() = true;
        assert!(techniques.killers && techniques.history);
        assert!(techniques.switch("Hash").is_none());
        for name in Techniques::NAMES {
            assert!(techniques.switch(name).is_some(), "{name}");
        }
    }
}
