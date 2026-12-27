//! Standard algebraic notation, the move format used in PGN files.

use crate::position::Position;
use crate::types::{Move, MoveKind, PieceKind};

/// Writes a legal move of `position`, for example `Nbd7`, `exd6` or `O-O+`.
pub fn san(position: &Position, mv: Move) -> String {
    let mut text = String::new();
    let mover = position
        .piece_on(mv.from)
        .expect("a legal move starts on a piece")
        .kind;
    let captures = position.piece_on(mv.to).is_some() || mv.kind == MoveKind::EnPassant;
    let from = mv.from.to_string();

    if mv.kind == MoveKind::Castle {
        text.push_str(if mv.to.file() == 6 { "O-O" } else { "O-O-O" });
    } else {
        if mover == PieceKind::Pawn {
            if captures {
                text.push_str(&from[..1]);
            }
        } else {
            text.push(mover.letter().to_ascii_uppercase());
            text.push_str(origin(position, mv, &from));
        }
        if captures {
            text.push('x');
        }
        text.push_str(&mv.to.to_string());
        if let MoveKind::Promotion(kind) = mv.kind {
            text.push('=');
            text.push(kind.letter().to_ascii_uppercase());
        }
    }

    let mut after = position.clone();
    after.make(mv);
    if after.in_check() {
        let mated = after.legal_moves().is_empty();
        text.push(if mated { '#' } else { '+' });
    }
    text
}

/// The part of `from` needed to tell the move from those of equal pieces that
/// can reach the same square: nothing, the file, the rank or both.
fn origin<'a>(position: &Position, mv: Move, from: &'a str) -> &'a str {
    let kind = position.piece_on(mv.from);
    let legal = position.legal_moves();
    let rivals = || {
        legal.iter().filter(|other| {
            other.to == mv.to && other.from != mv.from && position.piece_on(other.from) == kind
        })
    };
    if rivals().next().is_none() {
        ""
    } else if rivals().all(|other| other.from.file() != mv.from.file()) {
        &from[..1]
    } else if rivals().all(|other| other.from.rank() != mv.from.rank()) {
        &from[1..]
    } else {
        from
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_moves_as_in_pgn() {
        for (fen, uci, expected) in [
            (crate::fen::START_FEN, "e2e4", "e4"),
            (crate::fen::START_FEN, "g1f3", "Nf3"),
            ("4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 1", "e5d6", "exd6"),
            ("4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1", "e1g1", "O-O"),
            ("3k4/8/8/8/8/8/8/R3K2R w KQ - 0 1", "e1c1", "O-O-O+"),
            ("1n2k3/P7/8/8/8/8/8/4K3 w - - 0 1", "a7b8q", "axb8=Q+"),
            ("6k1/5ppp/8/8/8/8/8/R3K3 w - - 0 1", "a1a8", "Ra8#"),
            // Told apart by file, by rank and by both.
            ("4k3/8/8/8/8/8/8/1N1K1N2 w - - 0 1", "b1d2", "Nbd2"),
            ("4k3/8/8/N7/8/8/8/N3K3 w - - 0 1", "a1b3", "N1b3"),
            ("8/2k5/8/8/4Q2Q/8/K7/7Q w - - 0 1", "e4e1", "Qee1"),
            ("8/2k5/8/8/4Q2Q/8/K7/7Q w - - 0 1", "h1e1", "Q1e1"),
            ("8/2k5/8/8/4Q2Q/8/K7/7Q w - - 0 1", "h4e1", "Qh4e1"),
            // The knight on f1 is pinned, so there is nothing to tell apart.
            ("4k3/8/8/8/8/8/8/1N2KN1r w - - 0 1", "b1d2", "Nd2"),
        ] {
            let position: Position = fen.parse().expect(fen);
            let mv = position.find_move(uci).expect(uci);
            assert_eq!(san(&position, mv), expected, "{fen}");
        }
    }
}
