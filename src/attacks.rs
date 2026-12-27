//! Squares attacked by each piece, from tables computed at compile time.
//!
//! Sliding pieces use one ray per direction, cut at the first blocker.

use crate::bitboard::Bitboard;
use crate::types::{Color, Square};

/// Steps as (file, rank). The first four increase the square index.
const DIRECTIONS: [(i8, i8); 8] = [
    (0, 1),
    (1, 0),
    (1, 1),
    (-1, 1),
    (0, -1),
    (-1, 0),
    (-1, -1),
    (1, -1),
];
const ROOK_DIRECTIONS: [usize; 4] = [0, 1, 4, 5];
const BISHOP_DIRECTIONS: [usize; 4] = [2, 3, 6, 7];

const KNIGHT_STEPS: [(i8, i8); 8] = [
    (1, 2),
    (2, 1),
    (2, -1),
    (1, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
];

static KNIGHT: [u64; 64] = step_table(&KNIGHT_STEPS);
static KING: [u64; 64] = step_table(&DIRECTIONS);
static PAWN: [[u64; 64]; 2] = [
    step_table(&[(-1, 1), (1, 1)]),
    step_table(&[(-1, -1), (1, -1)]),
];
static RAYS: [[u64; 64]; 8] = ray_table();
static BETWEEN: [[u64; 64]; 64] = pair_tables().0;
static LINE: [[u64; 64]; 64] = pair_tables().1;

/// The square one step away, as an index, or `None` off the board.
const fn step(square: usize, (file, rank): (i8, i8)) -> Option<usize> {
    let file = (square % 8) as i8 + file;
    let rank = (square / 8) as i8 + rank;
    if file < 0 || file > 7 || rank < 0 || rank > 7 {
        None
    } else {
        Some(rank as usize * 8 + file as usize)
    }
}

const fn step_table(steps: &[(i8, i8)]) -> [u64; 64] {
    let mut table = [0; 64];
    let mut square = 0;
    while square < 64 {
        let mut i = 0;
        while i < steps.len() {
            if let Some(target) = step(square, steps[i]) {
                table[square] |= 1 << target;
            }
            i += 1;
        }
        square += 1;
    }
    table
}

const fn ray_table() -> [[u64; 64]; 8] {
    let mut table = [[0; 64]; 8];
    let mut direction = 0;
    while direction < 8 {
        let mut square = 0;
        while square < 64 {
            let mut current = square;
            while let Some(next) = step(current, DIRECTIONS[direction]) {
                table[direction][square] |= 1 << next;
                current = next;
            }
            square += 1;
        }
        direction += 1;
    }
    table
}

/// For each pair of aligned squares: the squares strictly between them, and
/// the whole line through them. Pairs that are not aligned get empty sets.
const fn pair_tables() -> ([[u64; 64]; 64], [[u64; 64]; 64]) {
    let rays = ray_table();
    let mut between = [[0; 64]; 64];
    let mut line = [[0; 64]; 64];
    let mut from = 0;
    while from < 64 {
        let mut direction = 0;
        while direction < 8 {
            let opposite = (direction + 4) % 8;
            let whole_line = rays[direction][from] | rays[opposite][from] | 1 << from;
            let mut passed = 0;
            let mut current = from;
            while let Some(next) = step(current, DIRECTIONS[direction]) {
                between[from][next] = passed;
                line[from][next] = whole_line;
                passed |= 1 << next;
                current = next;
            }
            direction += 1;
        }
        from += 1;
    }
    (between, line)
}

fn ray_attacks(direction: usize, square: Square, occupied: Bitboard) -> u64 {
    let ray = RAYS[direction][square.index()];
    let blockers = ray & occupied.0;
    if blockers == 0 {
        return ray;
    }
    let nearest = if direction < 4 {
        blockers.trailing_zeros()
    } else {
        63 - blockers.leading_zeros()
    };
    ray ^ RAYS[direction][nearest as usize]
}

pub fn knight(square: Square) -> Bitboard {
    Bitboard(KNIGHT[square.index()])
}

pub fn king(square: Square) -> Bitboard {
    Bitboard(KING[square.index()])
}

/// Squares a pawn of `color` standing on `square` attacks.
pub fn pawn(color: Color, square: Square) -> Bitboard {
    Bitboard(PAWN[color.index()][square.index()])
}

pub fn rook(square: Square, occupied: Bitboard) -> Bitboard {
    Bitboard(
        ROOK_DIRECTIONS
            .iter()
            .fold(0, |all, &d| all | ray_attacks(d, square, occupied)),
    )
}

pub fn bishop(square: Square, occupied: Bitboard) -> Bitboard {
    Bitboard(
        BISHOP_DIRECTIONS
            .iter()
            .fold(0, |all, &d| all | ray_attacks(d, square, occupied)),
    )
}

/// Squares strictly between two aligned squares; empty if not aligned.
pub fn between(a: Square, b: Square) -> Bitboard {
    Bitboard(BETWEEN[a.index()][b.index()])
}

/// The whole line through two aligned squares; empty if not aligned.
pub fn line(a: Square, b: Square) -> Bitboard {
    Bitboard(LINE[a.index()][b.index()])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(squares: &str) -> Bitboard {
        squares
            .split_whitespace()
            .fold(Bitboard::EMPTY, |all, s| all | Bitboard::of(sq(s)))
    }

    fn sq(name: &str) -> Square {
        name.parse().unwrap()
    }

    #[test]
    fn steps_do_not_wrap_around_the_board() {
        assert_eq!(knight(sq("a1")), set("b3 c2"));
        assert_eq!(knight(sq("h4")), set("g2 f3 f5 g6"));
        assert_eq!(king(sq("h8")), set("g8 g7 h7"));
        assert_eq!(pawn(Color::White, sq("a2")), set("b3"));
        assert_eq!(pawn(Color::Black, sq("h7")), set("g6"));
        assert_eq!(pawn(Color::White, sq("e8")), Bitboard::EMPTY);
    }

    #[test]
    fn sliders_stop_at_the_first_blocker_and_include_it() {
        let occupied = set("d6 d7 b4 f4 d1 f6 b2 a1");
        assert_eq!(rook(sq("d4"), occupied), set("d5 d6 c4 b4 e4 f4 d3 d2 d1"));
        assert_eq!(
            bishop(sq("d4"), occupied),
            set("e5 f6 c3 b2 c5 b6 a7 e3 f2 g1")
        );
    }

    #[test]
    fn between_and_line_cover_only_aligned_squares() {
        assert_eq!(between(sq("a1"), sq("d4")), set("b2 c3"));
        assert_eq!(between(sq("e8"), sq("e5")), set("e7 e6"));
        assert_eq!(between(sq("e4"), sq("e5")), Bitboard::EMPTY);
        assert_eq!(between(sq("a1"), sq("b3")), Bitboard::EMPTY);
        assert_eq!(line(sq("b2"), sq("c3")), set("a1 b2 c3 d4 e5 f6 g7 h8"));
        assert_eq!(line(sq("a1"), sq("b3")), Bitboard::EMPTY);
    }
}
