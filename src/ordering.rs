//! Move ordering: which moves the search tries first.

use crate::position::Position;
use crate::types::Move;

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
