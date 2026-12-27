//! Move ordering: which moves the search tries first.
//!
//! An ordering may learn during a search. The main search asks for `order` and
//! reports each cutoff to `learn`; the quiescence search uses `order_settling`
//! and teaches nothing.

use crate::position::Position;
use crate::search::MAX_DEPTH;
use crate::types::{Color, Move, MoveKind, PieceKind};

/// A swappable move ordering. The search tries moves exactly in the order
/// left in `moves`, at every node including the root.
pub trait MoveOrdering {
    /// `hint` is a move likely to be the best, from an earlier search. `ply` is
    /// the distance from the root.
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>, ply: u32);

    fn order_settling(&self, position: &Position, moves: &mut [Move]) {
        self.order(position, moves, None, 0);
    }

    /// The last move of `tried` was so good that the opponent would avoid the
    /// position, so the moves after it were skipped. `depth` is how many
    /// half-moves ahead the search was looking.
    fn learn(&mut self, _position: &Position, _tried: &[Move], _depth: u32, _ply: u32) {}
}

/// The hint first, then the order in which the moves were generated.
#[derive(Clone, Copy, Debug, Default)]
pub struct GenerationOrder;

impl MoveOrdering for GenerationOrder {
    fn order(&self, _position: &Position, moves: &mut [Move], hint: Option<Move>, _ply: u32) {
        if let Some(index) = hint.and_then(|hint| moves.iter().position(|&mv| mv == hint)) {
            moves[..=index].rotate_right(1);
        }
    }
}

/// The hint, then captures and promotions, then the other moves as generated.
///
/// Captures go from the most to the least valuable victim and, for equal
/// victims, from the least to the most valuable attacker.
#[derive(Clone, Copy, Debug, Default)]
pub struct CapturesFirst;

impl MoveOrdering for CapturesFirst {
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>, _ply: u32) {
        sort_by_priority(moves, |mv| {
            if Some(mv) == hint {
                i32::MAX
            } else {
                capture_priority(position, mv)
            }
        });
    }
}

/// How many killer moves are kept for each distance from the root.
const KILLER_SLOTS: usize = 2;
/// Priorities of captures start here, above every killer move.
const CAPTURES: i32 = 1 << 20;
/// Priority of the newest killer move, above every history score.
const KILLER: i32 = 1 << 19;
/// History scores stay between minus and plus this value.
const HISTORY_LIMIT: i32 = 1 << 14;

/// `CapturesFirst`, plus what the current search learned about quiet moves
/// (those that neither capture nor promote).
///
/// With `KILLERS`, the last quiet moves that caused a cutoff at the same
/// distance from the root come right after the captures. With `HISTORY`, the
/// other quiet moves are sorted by how often a move of the same color between
/// the same two squares caused a cutoff anywhere in the tree.
#[derive(Clone, Debug)]
pub struct Learning<const KILLERS: bool, const HISTORY: bool> {
    /// By distance from the root, newest first.
    killers: Vec<[Option<Move>; KILLER_SLOTS]>,
    /// By color, origin and destination.
    history: Vec<[[i32; 64]; 64]>,
}

impl<const KILLERS: bool, const HISTORY: bool> Learning<KILLERS, HISTORY> {
    pub fn new() -> Self {
        Learning {
            killers: vec![[None; KILLER_SLOTS]; if KILLERS { MAX_DEPTH as usize } else { 0 }],
            history: vec![[[0; 64]; 64]; if HISTORY { 2 } else { 0 }],
        }
    }

    fn quiet_priority(&self, side: Color, mv: Move, ply: u32) -> i32 {
        if KILLERS
            && let Some(slot) = self.killers[ply as usize]
                .iter()
                .position(|&killer| killer == Some(mv))
        {
            return KILLER - slot as i32;
        }
        if HISTORY {
            self.history[side.index()][mv.from.index()][mv.to.index()]
        } else {
            0
        }
    }

    /// Moves a history score up or down. The closer it is to the limit, the
    /// less it moves, so it never goes past it.
    fn adjust(&mut self, side: Color, mv: Move, change: i32) {
        let score = &mut self.history[side.index()][mv.from.index()][mv.to.index()];
        *score += change - *score * change.abs() / HISTORY_LIMIT;
    }
}

impl<const KILLERS: bool, const HISTORY: bool> Default for Learning<KILLERS, HISTORY> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const KILLERS: bool, const HISTORY: bool> MoveOrdering for Learning<KILLERS, HISTORY> {
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>, ply: u32) {
        let side = position.side_to_move();
        sort_by_priority(moves, |mv| {
            if Some(mv) == hint {
                return i32::MAX;
            }
            match capture_priority(position, mv) {
                0 => self.quiet_priority(side, mv, ply),
                priority => CAPTURES + priority,
            }
        });
    }

    fn order_settling(&self, position: &Position, moves: &mut [Move]) {
        CapturesFirst.order(position, moves, None, 0);
    }

    fn learn(&mut self, position: &Position, tried: &[Move], depth: u32, ply: u32) {
        let Some((&best, earlier)) = tried.split_last() else {
            return;
        };
        let is_quiet = |mv| capture_priority(position, mv) == 0;
        if !is_quiet(best) {
            return;
        }
        if KILLERS {
            let killers = &mut self.killers[ply as usize];
            if killers[0] != Some(best) {
                killers.rotate_right(1);
                killers[0] = Some(best);
            }
        }
        if HISTORY {
            let side = position.side_to_move();
            let change = (depth * depth) as i32;
            self.adjust(side, best, change);
            for &mv in earlier.iter().filter(|&&mv| is_quiet(mv)) {
                self.adjust(side, mv, -change);
            }
        }
    }
}

/// Highest priority first; moves with the same priority keep their order.
fn sort_by_priority(moves: &mut [Move], priority: impl Fn(Move) -> i32) {
    // Insertion sort: the lists are short.
    let mut priorities = [0; 256];
    for current in 0..moves.len() {
        let mv = moves[current];
        let priority = priority(mv);
        let mut slot = current;
        while slot > 0 && priorities[slot - 1] < priority {
            priorities[slot] = priorities[slot - 1];
            moves[slot] = moves[slot - 1];
            slot -= 1;
        }
        priorities[slot] = priority;
        moves[slot] = mv;
    }
}

/// 0 for moves that neither capture nor promote.
fn capture_priority(position: &Position, mv: Move) -> i32 {
    let rank = |kind: PieceKind| kind.index() as i32 + 1;
    let victim = match mv.kind {
        MoveKind::EnPassant => rank(PieceKind::Pawn),
        _ => position.piece_on(mv.to).map_or(0, |piece| rank(piece.kind)),
    };
    let promotion = match mv.kind {
        MoveKind::Promotion(kind) => rank(kind),
        _ => 0,
    };
    if victim + promotion == 0 {
        return 0;
    }
    let attacker = position
        .piece_on(mv.from)
        .map_or(0, |piece| rank(piece.kind));
    (victim + promotion) * 10 - attacker
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ordered(fen: &str, ordering: &impl MoveOrdering, hint: Option<&str>) -> Vec<String> {
        let position: Position = fen.parse().expect(fen);
        let hint = hint.map(|text| position.find_move(text).expect(text));
        let mut moves = position.legal_moves();
        ordering.order(&position, &mut moves, hint, 0);
        moves.iter().map(|mv| mv.to_string()).collect()
    }

    #[test]
    fn best_captures_come_first() {
        // The pawn and the queen can take the queen; the queen can take a pawn.
        let fen = "4k3/8/8/3q4/2P5/3Q3p/8/4K3 w - - 0 1";
        let moves = ordered(fen, &CapturesFirst, None);
        assert_eq!(moves[..3], ["c4d5", "d3d5", "d3h3"]);
        let moves = ordered(fen, &CapturesFirst, Some("e1e2"));
        assert_eq!(moves[..3], ["e1e2", "c4d5", "d3d5"]);
    }

    #[test]
    fn learned_moves_come_after_the_captures() {
        // White can capture on d5 and h3.
        let fen = "4k3/8/8/3q4/2P5/3Q3p/8/4K3 w - - 0 1";
        let position: Position = fen.parse().unwrap();
        let find = |text: &str| position.find_move(text).expect(text);
        let after = |ordering: &dyn Fn(&mut [Move])| {
            let mut moves = position.legal_moves();
            ordering(&mut moves);
            moves[3..6]
                .iter()
                .map(|mv| mv.to_string())
                .collect::<Vec<_>>()
        };

        let mut killers = Learning::<true, false>::new();
        for text in ["d3d1", "e1f2", "d3e2", "d3e2"] {
            killers.learn(&position, &[find("c4d5"), find(text)], 3, 5);
        }
        let first = after(&|moves| killers.order(&position, moves, None, 5));
        assert_eq!(first[..2], ["d3e2", "e1f2"]);
        // Another distance from the root learned nothing.
        let untouched = after(&|moves| CapturesFirst.order(&position, moves, None, 0));
        let other = after(&|moves| killers.order(&position, moves, None, 4));
        assert_eq!(other, untouched);

        let mut history = Learning::<false, true>::new();
        history.learn(&position, &[find("e1f2")], 2, 0);
        history.learn(&position, &[find("d3d1")], 3, 7);
        let first = after(&|moves| history.order(&position, moves, None, 1));
        assert_eq!(first[..2], ["d3d1", "e1f2"]);
        // Failing before a better move lowers the score.
        history.learn(&position, &[find("d3d1"), find("d3e2")], 4, 7);
        let first = after(&|moves| history.order(&position, moves, None, 1));
        assert_eq!(first[..2], ["d3e2", "e1f2"]);

        let mut both = Learning::<true, true>::new();
        both.learn(&position, &[find("d3d1")], 9, 0);
        both.learn(&position, &[find("e1f2")], 1, 5);
        let first = after(&|moves| both.order(&position, moves, None, 5));
        assert_eq!(first[..2], ["e1f2", "d3d1"]);
    }

    #[test]
    fn captures_teach_nothing_and_history_stays_within_its_limit() {
        let position: Position = "4k3/8/8/3q4/2P5/3Q3p/8/4K3 w - - 0 1".parse().unwrap();
        let find = |text: &str| position.find_move(text).expect(text);
        let mut ordering = Learning::<true, true>::new();
        ordering.learn(&position, &[find("e1f2"), find("c4d5")], 5, 0);
        assert_eq!(ordering.killers[0], [None; KILLER_SLOTS]);
        assert!(ordering.history.iter().flatten().flatten().all(|&s| s == 0));
        for _ in 0..10_000 {
            ordering.learn(&position, &[find("e1f2"), find("d3d1")], MAX_DEPTH, 0);
        }
        let score = |text| {
            let mv = find(text);
            ordering.history[0][mv.from.index()][mv.to.index()]
        };
        assert!((HISTORY_LIMIT / 2..=HISTORY_LIMIT).contains(&score("d3d1")));
        assert!((-HISTORY_LIMIT..=-HISTORY_LIMIT / 2).contains(&score("e1f2")));
    }

    #[test]
    fn ordering_keeps_every_move_and_the_order_of_quiet_ones() {
        let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1";
        let position: Position = fen.parse().unwrap();
        let generated = ordered(fen, &GenerationOrder, None);
        let by_captures = ordered(fen, &CapturesFirst, None);
        let is_quiet =
            |text: &&String| capture_priority(&position, position.find_move(text).unwrap()) == 0;
        assert_eq!(generated.len(), by_captures.len());
        let quiet = generated.iter().filter(is_quiet).collect::<Vec<_>>();
        assert!(by_captures.ends_with(&quiet.into_iter().cloned().collect::<Vec<_>>()));
        let mut sorted = [generated, by_captures];
        sorted.iter_mut().for_each(|list| list.sort());
        assert_eq!(sorted[0], sorted[1]);
    }
}
