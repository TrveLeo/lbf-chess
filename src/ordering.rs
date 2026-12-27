//! Move ordering: which moves the search tries first.

use crate::position::Position;
use crate::types::{Move, MoveKind, PieceKind};

/// A swappable move ordering. The search tries moves exactly in the order
/// left in `moves`, at every node including the root.
pub trait MoveOrdering {
    /// `hint` is a move likely to be the best, from an earlier search.
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>);
}

/// The hint first, then the order in which the moves were generated.
#[derive(Clone, Copy, Debug, Default)]
pub struct GenerationOrder;

impl MoveOrdering for GenerationOrder {
    fn order(&self, _position: &Position, moves: &mut [Move], hint: Option<Move>) {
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
    fn order(&self, position: &Position, moves: &mut [Move], hint: Option<Move>) {
        // Insertion sort: the lists are short and equal moves keep their order.
        let mut priorities = [0; 256];
        for current in 0..moves.len() {
            let mv = moves[current];
            let priority = if Some(mv) == hint {
                i32::MAX
            } else {
                capture_priority(position, mv)
            };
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
        ordering.order(&position, &mut moves, hint);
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
