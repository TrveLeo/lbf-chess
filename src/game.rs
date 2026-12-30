//! A game in progress: the position plus the history the draw rules need.

use crate::bitboard::Bitboard;
use crate::position::{Position, Undo};
use crate::types::{Move, PieceKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    Ongoing,
    Checkmate,
    Stalemate,
    /// Neither side has enough pieces to ever give checkmate.
    InsufficientMaterial,
    /// 50 moves by each side without a capture or pawn move.
    FiftyMoves,
    /// The same position for the third time.
    Repetition,
}

#[derive(Clone, Debug)]
pub struct Game {
    position: Position,
    /// `None` for a turn given away, which only a search does.
    played: Vec<(Option<Move>, Undo)>,
}

impl Game {
    pub fn new(position: Position) -> Game {
        Game {
            position,
            played: Vec::new(),
        }
    }

    pub fn position(&self) -> &Position {
        &self.position
    }

    /// Plays a move, which must be legal.
    pub fn play(&mut self, mv: Move) {
        let undo = self.position.make(mv);
        self.played.push((Some(mv), undo));
    }

    /// Gives the turn away, as a search may do to test a position. The side to
    /// move must not be in check.
    pub(crate) fn pass(&mut self) {
        let undo = self.position.pass();
        self.played.push((None, undo));
    }

    /// Whether the last thing done was to pass.
    pub(crate) fn just_passed(&self) -> bool {
        matches!(self.played.last(), Some((None, _)))
    }

    /// Takes back the last move and returns it, if there is one. A turn given
    /// away is taken back too, but there is no move to return.
    pub fn take_back(&mut self) -> Option<Move> {
        let (mv, undo) = self.played.pop()?;
        match mv {
            Some(mv) => self.position.unmake(mv, undo),
            None => self.position.unpass(undo),
        }
        mv
    }

    /// Draws that a player would have to claim over the board count as draws
    /// right away, as is usual between engines.
    pub fn status(&self) -> Status {
        if self.position.legal_moves().is_empty() {
            return if self.position.in_check() {
                Status::Checkmate
            } else {
                Status::Stalemate
            };
        }
        if self.position.has_insufficient_material() {
            Status::InsufficientMaterial
        } else if self.position.halfmove_clock() >= 100 {
            Status::FiftyMoves
        } else if self.occurrences() >= 3 {
            Status::Repetition
        } else {
            Status::Ongoing
        }
    }

    /// Whether a draw rule already applies, counting as a repetition a position
    /// that has occurred this many times: 3, by the rules. Ignores checkmate,
    /// which wins over the 50-move rule.
    pub fn is_draw_by_rule(&self, repetitions: usize) -> bool {
        self.position.halfmove_clock() >= 100
            || self.position.has_insufficient_material()
            || self.occurrences() >= repetitions
    }

    /// How many times the current position has occurred, including now.
    fn occurrences(&self) -> usize {
        // A capture or pawn move makes every earlier position unreachable, and
        // no real game goes through a turn given away.
        let reachable = usize::from(self.position.halfmove_clock());
        let earlier = self
            .played
            .iter()
            .rev()
            .take(reachable)
            .take_while(|(mv, _)| mv.is_some())
            .filter(|(_, undo)| undo.hash() == self.position.hash())
            .count();
        earlier + 1
    }
}

impl Position {
    /// True for bare kings, a single minor piece, or only bishops that all
    /// stand on squares of the same color.
    pub fn has_insufficient_material(&self) -> bool {
        let mating =
            self.kind(PieceKind::Pawn) | self.kind(PieceKind::Rook) | self.kind(PieceKind::Queen);
        if !mating.is_empty() {
            return false;
        }
        let knights = self.kind(PieceKind::Knight);
        let bishops = self.kind(PieceKind::Bishop);
        if (knights | bishops).count() <= 1 {
            return true;
        }
        let on_dark = bishops & Bitboard::DARK_SQUARES;
        knights.is_empty() && (on_dark.is_empty() || on_dark == bishops)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(fen: &str) -> Status {
        Game::new(fen.parse().unwrap()).status()
    }

    fn play(game: &mut Game, moves: &str) {
        for text in moves.split_whitespace() {
            let mv = game.position().find_move(text).expect(text);
            game.play(mv);
        }
    }

    #[test]
    fn detects_checkmate_and_stalemate() {
        let mut game = Game::new(Position::start());
        play(&mut game, "f2f3 e7e5 g2g4 d8h4");
        assert_eq!(game.status(), Status::Checkmate);
        assert_eq!(status("k7/2Q5/1K6/8/8/8/8/8 b - - 0 1"), Status::Stalemate);
    }

    #[test]
    fn third_occurrence_is_a_draw() {
        let mut game = Game::new(Position::start());
        play(&mut game, "g1f3 g8f6 f3g1 f6g8 g1f3 g8f6 f3g1");
        assert_eq!(game.status(), Status::Ongoing);
        play(&mut game, "f6g8");
        assert_eq!(game.status(), Status::Repetition);
        game.take_back();
        assert_eq!(game.status(), Status::Ongoing);
    }

    #[test]
    fn lost_castling_rights_make_a_different_position() {
        let mut game = Game::new("4k3/8/8/8/8/8/P7/4K2R w K - 0 1".parse().unwrap());
        // The right is lost on the first move, so the start does not count.
        play(&mut game, "h1g1 e8d8 g1h1 d8e8 h1g1 e8d8 g1h1 d8e8");
        assert_eq!(game.status(), Status::Ongoing);
        play(&mut game, "h1g1");
        assert_eq!(game.status(), Status::Repetition);
    }

    #[test]
    fn lost_en_passant_right_makes_a_different_position() {
        let start = "4k3/3p4/8/4P3/8/8/8/4K3 b - - 0 1";
        let mut game = Game::new(start.parse().unwrap());
        // The capture is possible only the first time the position appears.
        play(&mut game, "d7d5 e1e2 e8e7 e2e1 e7e8 e1e2 e8e7 e2e1 e7e8");
        assert_eq!(game.status(), Status::Ongoing);
        play(&mut game, "e1e2");
        assert_eq!(game.status(), Status::Repetition);
    }

    #[test]
    fn fifty_moves_without_progress_is_a_draw_unless_mate() {
        assert_eq!(status("4k3/8/8/8/8/8/8/R3K3 b - - 99 80"), Status::Ongoing);
        assert_eq!(
            status("4k3/8/8/8/8/8/8/R3K3 b - - 100 80"),
            Status::FiftyMoves
        );
        assert_eq!(
            status("R3k3/8/4K3/8/8/8/8/8 b - - 100 80"),
            Status::Checkmate
        );
        let mut game = Game::new("4k3/8/8/8/8/8/P7/R3K3 w - - 99 80".parse().unwrap());
        play(&mut game, "a2a3");
        assert_eq!(game.status(), Status::Ongoing);
        game.take_back();
        play(&mut game, "a1b1");
        assert_eq!(game.status(), Status::FiftyMoves);
    }

    #[test]
    fn passing_leaves_no_trace_and_cuts_the_history() {
        // With an en passant capture available, which passing gives up.
        for fen in [
            "rnbqkbnr/ppp1pppp/8/8/3pP3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 3",
            "4k3/8/8/8/8/8/8/R3K3 w Q - 7 20",
        ] {
            let mut game = Game::new(fen.parse().expect(fen));
            let before = game.position().clone();
            game.pass();
            assert!(game.just_passed());
            assert_ne!(game.position().side_to_move(), before.side_to_move());
            assert_eq!(game.position().en_passant(), None);
            assert_eq!(game.position().hash(), game.position().compute_hash());
            assert_eq!(game.take_back(), None);
            assert!(!game.just_passed());
            assert_eq!(game.position(), &before, "{fen}");
        }

        // The position comes back twice, but on the other side of a pass.
        let mut game = Game::new("4k3/8/8/8/8/8/8/R3K3 w - - 0 1".parse().unwrap());
        play(&mut game, "a1b1 e8d8 b1a1 d8e8");
        assert!(game.is_draw_by_rule(2));
        game.pass();
        play(&mut game, "e8d8 a1b1 d8e8 b1a1");
        assert!(
            game.is_draw_by_rule(2),
            "a repetition after the pass counts"
        );
        game.pass();
        assert!(!game.is_draw_by_rule(2), "one across a pass does not");
    }

    #[test]
    fn detects_insufficient_material() {
        for (pieces, expected) in [
            ("4k3/8/8/8/8/8/8/4K3", true),
            ("4k3/8/8/8/8/8/8/4KN2", true),
            ("4kb2/8/8/8/8/8/8/4K3", true),
            // f8 and c1 are both dark; f8 and f1 are not alike.
            ("4kb2/8/8/8/8/8/8/2B1K3", true),
            ("4kb2/8/8/8/8/8/8/4KB2", false),
            ("4kn2/8/8/8/8/8/8/4KN2", false),
            ("4k3/8/8/8/8/8/8/3NKN2", false),
            ("4k3/8/8/8/8/8/P7/4K3", false),
            ("4k3/8/8/8/8/8/8/R3K3", false),
        ] {
            let position: Position = format!("{pieces} w - - 0 1").parse().unwrap();
            assert_eq!(position.has_insufficient_material(), expected, "{pieces}");
        }
    }
}
