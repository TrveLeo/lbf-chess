//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::PieceSquares;
use crate::game::Game;
use crate::ordering::{CapturesFirst, Learning};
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
    /// Late move reductions: look less far ahead after the moves that the
    /// ordering leaves for last.
    pub lmr: bool,
}

impl Default for Techniques {
    fn default() -> Techniques {
        Techniques {
            history: true,
            lmr: true,
            ..Techniques::NONE
        }
    }
}

impl Techniques {
    pub const NAMES: [&str; 3] = ["Killers", "History", "LMR"];

    /// The baseline, version 1.0.0.
    pub const NONE: Techniques = Techniques {
        killers: false,
        history: false,
        lmr: false,
    };

    /// The switch with this name, ignoring case.
    pub fn switch(&mut self, name: &str) -> Option<&mut bool> {
        match name.to_ascii_lowercase().as_str() {
            "killers" => Some(&mut self.killers),
            "history" => Some(&mut self.history),
            "lmr" => Some(&mut self.lmr),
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
    macro_rules! run {
        ($ordering:expr) => {{
            let ordering = &mut $ordering;
            if techniques.lmr {
                search::<true>(game, limits, &PieceSquares, ordering, table, stop, on_step)
            } else {
                search::<false>(game, limits, &PieceSquares, ordering, table, stop, on_step)
            }
        }};
    }
    match (techniques.killers, techniques.history) {
        (false, false) => run!(CapturesFirst),
        (true, false) => run!(Learning::<true, false>::new()),
        (false, true) => run!(Learning::<false, true>::new()),
        (true, true) => run!(Learning::<true, true>::new()),
    }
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
