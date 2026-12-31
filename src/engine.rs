//! The current version of the engine: which swappable parts it is made of.

use std::sync::atomic::AtomicBool;

use crate::eval::{LoneKing, PieceSquares};
use crate::game::Game;
use crate::network::{Judge, Network};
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
    /// Judge positions with a neural network instead of piece-square tables.
    pub nnue: bool,
    /// Take a position that comes back for a draw at once, because the table
    /// can hide the third time.
    pub repetition: bool,
    /// Give up a branch where the side to move would do well even after giving
    /// its turn away.
    pub null_move: bool,
    /// Principal variation search: ask first only whether each later move beats
    /// the best one so far.
    pub pvs: bool,
    /// Judge the endings against a lone king by a rule that tells the way to mate.
    pub lone_king: bool,
}

impl Default for Techniques {
    fn default() -> Techniques {
        Techniques {
            history: true,
            lmr: true,
            nnue: true,
            repetition: true,
            null_move: true,
            pvs: true,
            lone_king: true,
            ..Techniques::NONE
        }
    }
}

impl Techniques {
    pub const NAMES: [&str; 8] = [
        "Killers",
        "History",
        "LMR",
        "NNUE",
        "Repetition",
        "NullMove",
        "PVS",
        "LoneKing",
    ];

    /// The baseline, version 1.0.0.
    pub const NONE: Techniques = Techniques {
        killers: false,
        history: false,
        lmr: false,
        nnue: false,
        repetition: false,
        null_move: false,
        pvs: false,
        lone_king: false,
    };

    /// The switch with this name, ignoring case.
    pub fn switch(&mut self, name: &str) -> Option<&mut bool> {
        match name.to_ascii_lowercase().as_str() {
            "killers" => Some(&mut self.killers),
            "history" => Some(&mut self.history),
            "lmr" => Some(&mut self.lmr),
            "nnue" => Some(&mut self.nnue),
            "repetition" => Some(&mut self.repetition),
            "nullmove" => Some(&mut self.null_move),
            "pvs" => Some(&mut self.pvs),
            "loneking" => Some(&mut self.lone_king),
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
    macro_rules! run_with {
        ($evaluator:expr, $ordering:expr) => {{
            let (evaluator, ordering) = (&mut $evaluator, &mut $ordering);
            macro_rules! go {
                ($lmr:literal, $repeat:literal) => {
                    match (techniques.null_move, techniques.pvs) {
                        (false, false) => go!($lmr, $repeat, false, false),
                        (false, true) => go!($lmr, $repeat, false, true),
                        (true, false) => go!($lmr, $repeat, true, false),
                        (true, true) => go!($lmr, $repeat, true, true),
                    }
                };
                ($lmr:literal, $repeat:literal, $null:literal, $pvs:literal) => {
                    search::<$lmr, $repeat, $null, $pvs>(
                        game, limits, evaluator, ordering, table, stop, on_step,
                    )
                };
            }
            match (techniques.lmr, techniques.repetition) {
                (false, false) => go!(false, false),
                (false, true) => go!(false, true),
                (true, false) => go!(true, false),
                (true, true) => go!(true, true),
            }
        }};
    }
    macro_rules! run {
        ($ordering:expr) => {
            match (techniques.nnue, techniques.lone_king) {
                (false, false) => run_with!(PieceSquares, $ordering),
                (false, true) => run_with!(LoneKing(PieceSquares), $ordering),
                (true, false) => run_with!(Judge::new(Network::current()), $ordering),
                (true, true) => run_with!(LoneKing(Judge::new(Network::current())), $ordering),
            }
        };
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
    use crate::game::Status;
    use crate::search::MAX_DEPTH;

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

    /// Without the rule for a lone king, these end in a draw by the 50-move rule.
    #[test]
    fn mates_a_lone_king() {
        for fen in [
            "8/8/8/5R2/1k3K2/8/8/8 w - - 0 1",
            "8/8/8/8/B7/8/k7/4B2K w - - 0 1",
        ] {
            let techniques = Techniques {
                lone_king: true,
                ..Techniques::default()
            };
            let mut game = Game::new(fen.parse().expect(fen));
            let mut table = Table::new(DEFAULT_HASH);
            let limits = Limits {
                nodes: Some(20_000),
                ..Limits::depth(MAX_DEPTH)
            };
            let stop = AtomicBool::new(false);
            while game.status() == Status::Ongoing {
                let report = think(&mut game, &limits, techniques, &mut table, &stop, |_| {});
                game.play(report.best.expect("the game goes on"));
            }
            assert_eq!(game.status(), Status::Checkmate, "{fen}");
        }
    }

    /// The end of a real game: White is winning, but each time the rook goes
    /// back to a square, the table still says so and hides the draw.
    #[test]
    fn a_winning_side_does_not_repeat_the_position() {
        let last_position = |techniques: Techniques| {
            let position = "R7/P5k1/2K5/8/7p/7P/6P1/r7 w - - 33 41".parse().unwrap();
            let mut game = Game::new(position);
            let mut table = Table::new(DEFAULT_HASH);
            let limits = Limits {
                nodes: Some(100_000),
                ..Limits::depth(MAX_DEPTH)
            };
            let stop = AtomicBool::new(false);
            let moves = "c6b7 a1b1 b7a6 b1a1 a6b6 a1b1 b6a6 b1a1 a6b6 a1b1 b6c6 b1a1 c6b7 a1b1";
            for (index, text) in moves.split(' ').enumerate() {
                if index % 2 == 0 {
                    // Fills the table, as during the game.
                    think(&mut game, &limits, techniques, &mut table, &stop, |_| {});
                }
                let mv = game.position().find_move(text).expect(text);
                game.play(mv);
            }
            let report = think(&mut game, &limits, techniques, &mut table, &stop, |_| {});
            let best = report.best.expect("there are legal moves");
            game.play(best);
            // Whether Black can answer with the third repetition.
            let replies = game.position().legal_moves();
            let draw = replies.iter().any(|&reply| {
                game.play(reply);
                let draw = game.status() == Status::Repetition;
                game.take_back();
                draw
            });
            (best.to_string(), draw)
        };
        let fixed = Techniques {
            repetition: true,
            ..Techniques::default()
        };
        let old = Techniques {
            repetition: false,
            ..Techniques::default()
        };
        assert_eq!(last_position(old), ("b7c6".to_string(), true));
        assert!(!last_position(fixed).1);
    }
}
