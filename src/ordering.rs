//! Move ordering: which moves the search tries first.

use crate::position::Position;
use crate::types::Move;

/// A swappable move ordering. The search tries moves exactly in the order
/// left in `moves`, at every node including the root.
pub trait MoveOrdering {
    fn order(&self, position: &Position, moves: &mut [Move]);
}

/// Keeps the order in which the moves were generated.
#[derive(Clone, Copy, Debug, Default)]
pub struct GenerationOrder;

impl MoveOrdering for GenerationOrder {
    fn order(&self, _position: &Position, _moves: &mut [Move]) {}
}
