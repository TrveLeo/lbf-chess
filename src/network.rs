//! The neural network that judges positions, with whole numbers only.
//!
//! examples/train.rs explains how the network works and creates its weights.
//! Here, each view of the board is kept from White's and from Black's side, and
//! a move only adds and subtracts the rows of the pieces that changed.

use std::sync::LazyLock;

use crate::eval::Evaluator;
use crate::position::{Position, capture_square, castling_rook};
use crate::types::{Color, Move, MoveKind, Piece, PieceKind, Square};

pub const INPUTS: usize = 768;
pub const HIDDEN: usize = 128;
/// How many weights a network has while it is trained: a row for each input,
/// the biases, the outputs for each view and the bias of the output.
pub const WEIGHTS: usize = (INPUTS + 1) * HIDDEN + 2 * HIDDEN + 1;

/// Limits of the trained weights, so that nothing below overflows: the rows of
/// 32 pieces and the biases add up to 16 bits, and the output to 32 bits.
pub const MAX_INPUT_WEIGHT: f32 = 0.99;
pub const MAX_OUTPUT_WEIGHT: f32 = 1.98;
/// What stands for 1 in the views and in the weights of the output.
const ONE: i32 = 1000;
const OUTPUT_ONE: i32 = 512;
/// What stands for 1 in the sum: squares lose their last 7 bits, to fit in 16.
const TOTAL_ONE: i32 = ONE * ONE / 128 * OUTPUT_ONE + OUTPUT_ONE / 2;
/// Keeps the scores far from the ones that mean a forced mate.
const MAX_SCORE: i64 = 20_000;

type Row = [i16; HIDDEN];

/// Trained by examples/train.rs; see experiments/nnue.
static CURRENT: LazyLock<Network> = LazyLock::new(|| {
    Network::from_bytes(include_bytes!("network.bin")).expect("the network file is whole")
});

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    inputs: Vec<Row>,
    biases: Row,
    /// For the side to move and for the other one.
    outputs: [Row; 2],
    output_bias: i32,
    /// Centipawns for each unit of the output.
    scale: i32,
}

impl Network {
    /// The network of this version of the engine.
    pub fn current() -> &'static Network {
        &CURRENT
    }

    /// Rounds the weights of a trained network, given in the order of `WEIGHTS`.
    pub fn rounded(weights: &[f32], scale: f32) -> Network {
        assert_eq!(weights.len(), WEIGHTS);
        let row = |index: usize, one: i32| -> Row {
            std::array::from_fn(|n| (weights[index * HIDDEN + n] * one as f32).round() as i16)
        };
        Network {
            inputs: (0..INPUTS).map(|input| row(input, ONE)).collect(),
            biases: row(INPUTS, ONE),
            outputs: [row(INPUTS + 1, OUTPUT_ONE), row(INPUTS + 2, OUTPUT_ONE)],
            output_bias: (weights[WEIGHTS - 1] * TOTAL_ONE as f32).round() as i32,
            scale: scale.round() as i32,
        }
    }

    pub fn to_bytes(&self) -> Vec<u8> {
        let rows = self
            .inputs
            .iter()
            .chain([&self.biases])
            .chain(&self.outputs);
        let mut bytes: Vec<u8> = rows.flatten().flat_map(|n| n.to_le_bytes()).collect();
        bytes.extend(self.output_bias.to_le_bytes());
        bytes.extend(self.scale.to_le_bytes());
        bytes
    }

    /// `None` if the size is not right.
    pub fn from_bytes(bytes: &[u8]) -> Option<Network> {
        let (rows, numbers) = bytes.split_at_checked((INPUTS + 3) * HIDDEN * 2)?;
        let (numbers, rest) = numbers.as_chunks::<4>();
        let &[output_bias, scale] = numbers else {
            return None;
        };
        let mut rows = rows.chunks(HIDDEN * 2).map(|bytes| -> Row {
            std::array::from_fn(|n| i16::from_le_bytes([bytes[2 * n], bytes[2 * n + 1]]))
        });
        let network = Network {
            inputs: rows.by_ref().take(INPUTS).collect(),
            biases: rows.next()?,
            outputs: [rows.next()?, rows.next()?],
            output_bias: i32::from_le_bytes(output_bias),
            scale: i32::from_le_bytes(scale),
        };
        rest.is_empty().then_some(network)
    }

    /// The score for the side to move, given its view and the other one.
    fn score(&self, views: [&Row; 2]) -> i32 {
        let mut total = self.output_bias;
        for (view, weights) in views.into_iter().zip(&self.outputs) {
            for (&value, &weight) in view.iter().zip(weights) {
                let value = value.clamp(0, ONE as i16);
                // The same as value * value / 128, but keeps to 16 bits.
                let square = (i32::from(value << 4) * i32::from(value << 5)) >> 16;
                total += i32::from(square as i16) * i32::from(weight);
            }
        }
        let score = i64::from(total) * i64::from(self.scale) / i64::from(TOTAL_ONE);
        score.clamp(-MAX_SCORE, MAX_SCORE) as i32
    }
}

/// Which input a piece turns on in the view of `side`, which sees its own
/// pieces first and the board from its own end.
fn input(side: Color, piece: Piece, square: Square) -> usize {
    let other = usize::from(piece.color != side);
    other * 384 + piece.kind.index() * 64 + (square.index() ^ (side.index() * 56))
}

type Placed = (Piece, Square);

/// The pieces that leave their squares and the ones that arrive in a move.
#[derive(Clone, Copy, Debug)]
struct Changes {
    gone: [Option<Placed>; 2],
    new: [Option<Placed>; 2],
}

impl Changes {
    const NONE: Changes = Changes {
        gone: [None; 2],
        new: [None; 2],
    };

    /// `position` is the one before the move.
    fn of(position: &Position, mv: Move) -> Changes {
        let mover = position
            .piece_on(mv.from)
            .expect("a legal move starts on a piece");
        let placed = Piece {
            kind: match mv.kind {
                MoveKind::Promotion(kind) => kind,
                _ => mover.kind,
            },
            ..mover
        };
        let target = capture_square(mv);
        let captured = position.piece_on(target).map(|piece| (piece, target));
        let mut changes = Changes {
            gone: [Some((mover, mv.from)), captured],
            new: [Some((placed, mv.to)), None],
        };
        if mv.kind == MoveKind::Castle {
            let rook = Piece {
                color: mover.color,
                kind: PieceKind::Rook,
            };
            let (from, to) = castling_rook(mv.to);
            changes.gone[1] = Some((rook, from));
            changes.new[1] = Some((rook, to));
        }
        changes
    }
}

/// The views of a position in the line being searched.
#[derive(Clone, Debug)]
struct Views {
    /// From White's and from Black's side.
    values: [Row; 2],
    /// `values` are only worked out when a score is needed.
    ready: bool,
    /// What the last move changed.
    changes: Changes,
}

/// Judges positions with a network, following the moves of the search.
#[derive(Clone, Debug)]
pub struct Judge<'a> {
    network: &'a Network,
    /// One for each position from the root; those after `last` are leftovers.
    line: Vec<Views>,
    last: usize,
}

impl Judge<'_> {
    pub fn new(network: &Network) -> Judge<'_> {
        let root = Views {
            values: [network.biases; 2],
            ready: true,
            changes: Changes::NONE,
        };
        Judge {
            network,
            line: vec![root],
            last: 0,
        }
    }

    /// Works out the views at `index` from the previous ones.
    fn update(&mut self, index: usize) {
        let (before, after) = self.line.split_at_mut(index);
        let (before, after) = (&before[index - 1], &mut after[0]);
        let Changes { gone, new } = after.changes;
        for side in [Color::White, Color::Black] {
            let row = |placed: Placed| &self.network.inputs[input(side, placed.0, placed.1)];
            let old = &before.values[side.index()];
            let values = &mut after.values[side.index()];
            match (gone.map(|p| p.map(row)), new.map(|p| p.map(row))) {
                ([Some(gone), None], [Some(new), None]) => {
                    for n in 0..HIDDEN {
                        values[n] = old[n] + new[n] - gone[n];
                    }
                }
                ([Some(gone), Some(taken)], [Some(new), None]) => {
                    for n in 0..HIDDEN {
                        values[n] = old[n] + new[n] - gone[n] - taken[n];
                    }
                }
                (gone, new) => {
                    *values = *old;
                    for row in new.into_iter().flatten() {
                        for n in 0..HIDDEN {
                            values[n] += row[n];
                        }
                    }
                    for row in gone.into_iter().flatten() {
                        for n in 0..HIDDEN {
                            values[n] -= row[n];
                        }
                    }
                }
            }
        }
        after.ready = true;
    }
}

impl Evaluator for Judge<'_> {
    fn start(&mut self, position: &Position) {
        self.last = 0;
        let values = &mut self.line[0].values;
        *values = [self.network.biases; 2];
        for square in position.occupied() {
            let piece = position.piece_on(square).expect("an occupied square");
            for side in [Color::White, Color::Black] {
                let row = &self.network.inputs[input(side, piece, square)];
                for (value, weight) in values[side.index()].iter_mut().zip(row) {
                    *value += weight;
                }
            }
        }
    }

    fn play(&mut self, position: &Position, mv: Move) {
        self.last += 1;
        if self.last == self.line.len() {
            self.line.push(self.line[0].clone());
        }
        let views = &mut self.line[self.last];
        views.changes = Changes::of(position, mv);
        views.ready = false;
    }

    fn take_back(&mut self) {
        self.last -= 1;
    }

    fn evaluate(&mut self, position: &Position) -> i32 {
        let known = (0..=self.last).rev().find(|&index| self.line[index].ready);
        for index in known.expect("the root is always ready") + 1..=self.last {
            self.update(index);
        }
        let us = position.side_to_move();
        let values = &self.line[self.last].values;
        self.network
            .score([&values[us.index()], &values[us.opposite().index()]])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Weights that differ from each other, as large as the trainer allows.
    fn network() -> Network {
        let mut state = 1u32;
        let mut random = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 16) as f32 / 65_535.0 * 2.0 - 1.0
        };
        let weights: Vec<f32> = (0..WEIGHTS)
            .map(|index| {
                random()
                    * if index < INPUTS * HIDDEN {
                        0.2
                    } else {
                        MAX_OUTPUT_WEIGHT
                    }
            })
            .collect();
        Network::rounded(&weights, 190.0)
    }

    fn score(network: &Network, position: &Position) -> i32 {
        let mut judge = Judge::new(network);
        judge.start(position);
        judge.evaluate(position)
    }

    /// Follows every line of `depth` moves, asking for scores only sometimes.
    fn follow(judge: &mut Judge, position: &mut Position, depth: u32, visited: &mut u32) {
        *visited += 1;
        if depth == 0 || visited.is_multiple_of(3) {
            assert_eq!(judge.evaluate(position), score(judge.network, position));
        }
        if depth == 0 {
            return;
        }
        for &mv in position.legal_moves().iter() {
            judge.play(position, mv);
            let undo = position.make(mv);
            follow(judge, position, depth - 1, visited);
            position.unmake(mv, undo);
            judge.take_back();
        }
    }

    #[test]
    fn following_moves_equals_starting_again() {
        let network = network();
        // Castling, en passant and promotions, with and without captures.
        for (fen, depth) in [
            (
                "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 0 1",
                2,
            ),
            ("8/2p5/3p4/KP5r/1R3p1k/8/4P1P1/8 w - - 0 1", 3),
            ("n1n5/PPPk4/8/8/8/8/4Kppp/5N1N b - - 0 1", 3),
        ] {
            let mut position: Position = fen.parse().unwrap();
            let mut judge = Judge::new(&network);
            judge.start(&position);
            follow(&mut judge, &mut position, depth, &mut 0);
        }
    }

    #[test]
    fn both_colors_are_judged_alike() {
        let network = network();
        for (white, black) in [
            (
                "4k3/8/8/8/8/8/P7/4K2R w - - 0 1",
                "4k2r/p7/8/8/8/8/8/4K3 b - - 0 1",
            ),
            (
                "4k3/3q4/8/8/2N5/8/P7/4K3 b - - 0 1",
                "4k3/p7/8/2n5/8/8/3Q4/4K3 w - - 0 1",
            ),
        ] {
            let [white, black] = [white, black].map(|fen| score(&network, &fen.parse().unwrap()));
            assert_eq!(white, black);
            assert_ne!(white, 0);
        }
    }

    #[test]
    fn largest_weights_do_not_overflow() {
        for sign in [1.0, -1.0] {
            let mut weights = vec![MAX_INPUT_WEIGHT; WEIGHTS];
            weights[(INPUTS + 1) * HIDDEN..].fill(MAX_OUTPUT_WEIGHT * sign);
            let network = Network::rounded(&weights, 1.0);
            // 256 numbers at the limit times 1.98, plus the bias.
            assert_eq!(score(&network, &Position::start()), 508 * sign as i32);
        }
    }

    #[test]
    fn networks_survive_being_written_and_read() {
        let network = network();
        let bytes = network.to_bytes();
        assert_eq!(Network::from_bytes(&bytes), Some(network));
        assert_eq!(Network::from_bytes(&bytes[..bytes.len() - 1]), None);
        assert_eq!(Network::from_bytes(&[&bytes[..], &[0]].concat()), None);
    }
}
