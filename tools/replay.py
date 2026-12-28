"""Following the moves of a game recorded by fastchess, one by one."""

import dataclasses
import math
import re

FILES = "abcdefgh"
START = "RNBQKBNR" + "P" * 8 + "." * 32 + "p" * 8 + "rnbqkbnr"
STRAIGHT = [(1, 0), (-1, 0), (0, 1), (0, -1)]
DIAGONAL = [(1, 1), (1, -1), (-1, 1), (-1, -1)]
KNIGHT = [(1, 2), (2, 1), (-1, 2), (-2, 1), (1, -2), (2, -1), (-1, -2), (-2, -1)]
STEPS = {
    "N": KNIGHT,
    "B": DIAGONAL,
    "R": STRAIGHT,
    "Q": STRAIGHT + DIAGONAL,
    "K": STRAIGHT + DIAGONAL,
}
MOVE = re.compile(r"([KQRBN])?([a-h])?([1-8])?x?([a-h][1-8])(?:=([QRBN]))?[+#]?$")
# Moves come as Nf3 {+0.25/7 0.120s}, or Nf3 {book} if chosen by the opening.
PLAYED = re.compile(r"(\S+)\s+\{([^}]*)\}")


@dataclasses.dataclass
class Step:
    board: str  # 64 characters from a1 to h8, "." for an empty square.
    move: str
    squares: tuple  # Origin and destination.
    score: float | None  # In pawns, from White's side; infinite for a mate.
    seconds: float


def square(name):
    return FILES.index(name[0]) + 8 * (int(name[1]) - 1)


def reaches(board, origin, target):
    """Whether the piece on `origin` attacks `target`."""
    piece = board[origin]
    files, ranks = target % 8 - origin % 8, target // 8 - origin // 8
    if piece in "Pp":
        return abs(files) == 1 and ranks == (1 if piece == "P" else -1)
    kind = piece.upper()
    if kind in "NK":
        return (files, ranks) in STEPS[kind]
    distance = max(abs(files), abs(ranks))
    if distance == 0 or files % distance or ranks % distance:
        return False
    step = (files // distance, ranks // distance)
    between = range(1, distance)
    return step in STEPS[kind] and all(
        board[origin + n * (step[0] + 8 * step[1])] == "." for n in between
    )


def in_check(board, white):
    king = board.index("K" if white else "k")
    return any(
        piece != "." and piece.isupper() != white and reaches(board, origin, king)
        for origin, piece in enumerate(board)
    )


def moved(board, origin, target, promotion=None):
    squares = list(board)
    piece = squares[origin]
    if piece in "Pp" and origin % 8 != target % 8 and squares[target] == ".":
        squares[origin - origin % 8 + target % 8] = "."  # En passant.
    if promotion:
        piece = promotion if piece == "P" else promotion.lower()
    squares[origin], squares[target] = ".", piece
    return "".join(squares)


def play(board, white, text):
    """Returns the board after the move and its two squares."""
    home = 0 if white else 56
    if text.startswith("O-O"):
        long = text.startswith("O-O-O")
        king, rook = (home + 2, home + 3) if long else (home + 6, home + 5)
        board = moved(board, home + 4, king)
        return moved(board, home if long else home + 7, rook), (home + 4, king)

    kind, file, rank, target, promotion = MOVE.match(text).groups()
    target = square(target)
    pawn = "P" if white else "p"
    if kind is None and file is None:
        back = -8 if white else 8
        origin = target + back
        if board[origin] != pawn:
            origin += back
        return moved(board, origin, target, promotion), (origin, target)

    piece = pawn if kind is None else kind if white else kind.lower()
    for origin, found in enumerate(board):
        fits = (
            found == piece
            and (file is None or FILES[origin % 8] == file)
            and (rank is None or origin // 8 + 1 == int(rank))
            and reaches(board, origin, target)
        )
        if fits:
            after = moved(board, origin, target, promotion)
            # The notation does not mention pieces that are not allowed to move.
            if not in_check(after, white):
                return after, (origin, target)
    raise ValueError(f"cannot play {text}")


def judgement(comment):
    """The engine's own score, in pawns, and the seconds it took to move."""
    found = re.match(r"([+-]?)(M?)([\d.]+)/\d+ ([\d.]+)s", comment)
    if not found:
        return None, 0
    sign, mate, value, seconds = found.groups()
    score = math.inf if mate else float(value)
    return -score if sign == "-" else score, float(seconds)


def start(game):
    """The first board of a game, given its PGN text, and if White moves first."""
    found = re.search(r'(?m)^\[FEN "(\S+) ([wb]) ', game)
    if not found:
        return START, True
    ranks = re.sub(r"\d", lambda empty: "." * int(empty[0]), found[1]).split("/")
    return "".join(reversed(ranks)), found[2] == "w"


def steps(game):
    """All the moves of a game, given its PGN text."""
    moves = game.split("\n\n", 1)[1]
    board, white = start(game)
    result = []
    for move, comment in PLAYED.findall(moves):
        board, squares = play(board, white, move)
        score, seconds = judgement(comment)
        if score is not None and not white:
            score = -score
        result.append(Step(board, move, squares, score, seconds))
        white = not white
    return result


def white_share(score):
    """How full White's part of the bar is, from 0 to 1."""
    if math.isinf(score):
        return 1.0 if score > 0 else 0.0
    return 1 / (1 + math.exp(-0.37 * score))
