#!/usr/bin/env python3
"""Reviews a game with an engine and writes a page to open in the browser.

Example:
    tools/review.py matches/name/games.pgn --game 7 --engine PATH/stockfish

The engine scores every position of the game. A move is judged by how much of
the chance of winning it gave away, compared with the best move: losing a pawn
matters in an equal position and hardly at all in a won one. The names of the
classes are the usual ones of game review sites, but the rules are our own, so
the results differ from theirs.

When the file has the scores that the players themselves gave, as fastchess
writes them, the page shows these too, next to the ones of the engine.

Other engines may review the same game, with --also NAME=PATH, once for each.
The page then shows the class of every move and the accuracy of both sides
according to each one. An engine that gives only its best move, like ours, has
no "great" moves, because these depend on the second best.

With the same engine and the same --nodes, the review is always the same. Page
text is in Portuguese.
"""

import argparse
import concurrent.futures
import dataclasses
import html
import json
import math
import os
import pathlib
import re
import shutil
import string
import subprocess

import matches
import pgn
import replay

PAGE = pathlib.Path(__file__).with_name("review.html")
VALUES = {"P": 1, "N": 3, "B": 3, "R": 5, "Q": 9, "K": 100}
# How much of the chance of winning a move may give away to be in each class.
CLASSES = [(0.02, "excellent"), (0.05, "good"), (0.10, "inaccuracy"), (0.20, "mistake")]
ONLY_MOVE = 0.10  # The second best move gives away at least this much.
WON = 0.90  # From here on, a sacrifice is not brilliant: many moves win.
SACRIFICE = 2  # Pawns.
# A chance is missed when the other side has just given away this much of its
# own, the player could get this far, does not, and still is not losing. Out of
# 100, like the numbers in the page.
GIFT, CHANCE, NOT_LOST = 5, 65, 35
LINE = 6  # Moves of the engine's line to show.


@dataclasses.dataclass
class Move:
    san: str
    uci: str
    comment: str
    before: str  # The boards, as in replay.py.
    after: str
    white: bool


@dataclasses.dataclass
class Choice:
    """One of the best moves of a position, with what the engine expects."""

    score: float  # In pawns, from White's side; infinite for a mate.
    mate: int | None  # Moves to the mate, whoever gives it.
    line: list  # In UCI notation, starting with the move itself.


# Chess notation.


def name(square):
    return replay.FILES[square % 8] + str(square // 8 + 1)


def play_uci(board, white, uci):
    origin, target = replay.square(uci[:2]), replay.square(uci[2:4])
    if board[origin] in "Kk" and abs(origin - target) == 2:
        return replay.play(board, white, "O-O" if target > origin else "O-O-O")[0]
    return replay.moved(board, origin, target, uci[4:].upper() or None)


def to_san(board, white, uci):
    """The usual notation, except that a mate gets the same "+" as a check."""
    origin, target = replay.square(uci[:2]), replay.square(uci[2:4])
    piece, after = board[origin], play_uci(board, white, uci)
    check = "+" if replay.in_check(after, not white) else ""
    if piece in "Kk" and abs(origin - target) == 2:
        return ("O-O" if target > origin else "O-O-O") + check
    if piece in "Pp":
        capture = f"{uci[0]}x" if origin % 8 != target % 8 else ""
        promotion = f"={uci[4].upper()}" if uci[4:] else ""
        return capture + name(target) + promotion + check
    rivals = [
        square
        for square, found in enumerate(board)
        if found == piece
        and square != origin
        and replay.reaches(board, square, target)
        and not replay.in_check(replay.moved(board, square, target), white)
    ]
    which = ""
    if rivals:
        if all(square % 8 != origin % 8 for square in rivals):
            which = uci[0]
        elif all(square // 8 != origin // 8 for square in rivals):
            which = uci[1]
        else:
            which = uci[:2]
    capture = "x" if board[target] != "." else ""
    return piece.upper() + which + capture + name(target) + check


def line_to_san(board, white, line):
    result = []
    for uci in line[:LINE]:
        result.append(to_san(board, white, uci))
        board, white = play_uci(board, white, uci), not white
    return result


def without_variations(text):
    depth, kept = 0, []
    for part in re.split(r"([()])", text):
        depth += (part == "(") - (part == ")")
        if depth == 0 and part != ")":
            kept.append(part)
    return "".join(kept)


def read_moves(game):
    """The moves of a game in PGN, whichever program wrote it."""
    text = re.sub(r"(?m)^\[.*\]\s*$|^%.*$", "", game)
    comments = []

    def put_aside(found):
        comments.append(" ".join((found[1] or found[2] or "").split()))
        return f" {{{len(comments) - 1}}} "

    # Comments may have anything inside, so they leave before the rest is read.
    text = re.sub(r"\{([^}]*)\}|;(.*)", put_aside, text)
    text = without_variations(text)
    text = re.sub(r"\b\d+\.+|\$\d+", " ", text)
    board, white = replay.start(game)
    moves = []
    for word in text.split():
        if word.startswith("{"):
            if moves and not moves[-1].comment:
                moves[-1].comment = comments[int(word[1:-1])]
            continue
        if word in ("1-0", "0-1", "1/2-1/2", "*"):
            break
        word = word.rstrip("!?").replace("0-0-0", "O-O-O").replace("0-0", "O-O")
        after, (origin, target) = replay.play(board, white, word)
        uci = name(origin) + name(target)
        if "=" in word:
            uci += word[word.index("=") + 1].lower()
        moves.append(Move(word, uci, "", board, after, white))
        board, white = after, not white
    return moves


# The engine.


class Engine:
    """A UCI engine that looks at one position at a time."""

    def __init__(self, path, nodes, cpus=None, options=()):
        command = ["taskset", "-c", cpus] if cpus else []
        self.process = subprocess.Popen(
            [*command, path], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True
        )
        self.nodes, self.name = nodes, path
        self.send("uci")
        for line in self.until("uciok"):
            if line.startswith("id name "):
                self.name = short(line.removeprefix("id name ").strip())
        for option, value in (*options, ("Threads", 1), ("Hash", 16), ("MultiPV", 2)):
            self.send(f"setoption name {option} value {value}")

    def send(self, text):
        self.process.stdin.write(text + "\n")
        self.process.stdin.flush()

    def until(self, last):
        lines = []
        for line in self.process.stdout:
            lines.append(line)
            if line.startswith(last):
                return lines
        raise RuntimeError(f"{self.name} stopped before {last}")

    def choices(self, start, played, white):
        """The best moves of the position after `played`, best first."""
        # Starting anew makes the answer independent of the earlier positions.
        self.send("ucinewgame")
        self.send("isready")
        self.until("readyok")
        self.send(f"position {start} moves {' '.join(played)}".removesuffix(" moves "))
        self.send(f"go nodes {self.nodes}")
        return read_choices(self.until("bestmove"), white)

    def close(self):
        self.send("quit")
        self.process.wait()


def read_choices(lines, white):
    """Reads the engine's answer; `white` says if White is to move."""
    found = {}
    for line in lines:
        score = re.search(r"\bscore (cp|mate) (-?\d+)", line)
        if not score or re.search(r"\b(lower|upper)bound\b", line):
            continue
        kind, value = score[1], int(score[2])
        side = 1 if white else -1
        if kind == "cp":
            pawns, mate = side * value / 100, None
        else:
            # "mate 0" means that the side to move is already mated.
            pawns, mate = side * (math.inf if value > 0 else -math.inf), abs(value)
        place = re.search(r"\bmultipv (\d+)", line)
        moves = re.search(r"\bpv (.+)", line)
        found[int(place[1]) if place else 1] = Choice(
            pawns, mate, moves[1].split() if moves else []
        )
    if not found:
        raise RuntimeError("the engine gave no score")
    return [found[place] for place in sorted(found)]


def analyse(game, path, nodes, workers, cpus=None, options=()):
    """What the engine says of each position, from the first to the last."""
    moves = read_moves(game)
    fen = re.search(r'(?m)^\[FEN "(.*)"\]', game)
    start = f"fen {fen[1]}" if fen else "startpos"
    first = replay.start(game)[1]
    played = [move.uci for move in moves]
    count = min(workers, len(moves) + 1)
    engines = [Engine(path, nodes, cpus, options) for _ in range(count)]
    try:

        def work(number):
            engine = engines[number]
            return {
                index: engine.choices(start, played[:index], first == (index % 2 == 0))
                for index in range(number, len(moves) + 1, len(engines))
            }

        with concurrent.futures.ThreadPoolExecutor(len(engines)) as pool:
            parts = list(pool.map(work, range(len(engines))))
    finally:
        for engine in engines:
            engine.close()
    found = {index: choices for part in parts for index, choices in part.items()}
    return [found[index] for index in range(len(moves) + 1)], engines[0].name


# Judging the moves.


def exchange(board, target, white):
    """What a side wins by starting the captures on a square, in pawns."""
    taken = board[target]
    attackers = sorted(
        (VALUES[piece.upper()], origin)
        for origin, piece in enumerate(board)
        if piece != "." and piece.isupper() == white and replay.reaches(board, origin, target)
    )
    for _, origin in attackers:
        after = replay.moved(board, origin, target)
        if not replay.in_check(after, white):
            return max(0, VALUES[taken.upper()] - exchange(after, target, not white))
    return 0


def hanging(board, white):
    """The most that the other side can win by capturing a piece, not a pawn."""
    return max(
        (
            exchange(board, square, not white)
            for square, piece in enumerate(board)
            if piece not in ".PpKk" and piece.isupper() == white
        ),
        default=0,
    )


def is_sacrifice(move):
    """Whether the move itself leaves a piece to be taken without full return."""
    captured = move.before[replay.square(move.uci[2:4])]
    gained = VALUES[captured.upper()] if captured != "." else 0
    offered = hanging(move.after, move.white)
    return offered - gained >= SACRIFICE and offered > hanging(move.before, move.white)


def share(score, white):
    """The chance of winning, from 0 to 1, counting a draw as half."""
    part = replay.white_share(score)
    return part if white else 1 - part


def accuracy(loss):
    """From 0 to 100, with the curve that Lichess publishes."""
    return min(max(103.1668 * math.exp(-4.354 * loss) - 3.1669, 0), 100)


def judge(move, previous, choices, after, forced=None):
    """The class of a move and how much of the chance of winning it gave away.

    `choices` are the best moves before it, `after` is the score once played.
    `forced` says if it was the only legal move; otherwise a single choice does.
    """
    best = share(choices[0].score, move.white)
    is_best = bool(choices[0].line) and choices[0].line[0] == move.uci
    loss = 0.0 if is_best else max(0.0, best - share(after, move.white))
    if forced or forced is None and len(choices) == 1:
        return "forced", 0.0
    second = share(choices[min(1, len(choices) - 1)].score, move.white)
    if loss <= CLASSES[0][0] and best >= 0.5 and second < WON and is_sacrifice(move):
        return "brilliant", loss
    if is_best:
        # Taking back a piece is easy to find, even when nothing else works.
        target = move.uci[2:4]
        takes = move.before[replay.square(target)] != "."
        takes_back = (
            takes
            and previous is not None
            and previous.uci[2:4] == target
            and previous.before[replay.square(target)] != "."
        )
        only = best - second >= ONLY_MOVE and not takes_back
        return ("great" if only else "best"), loss
    for limit, label in CLASSES:
        if loss < limit:
            return label, loss
    return "blunder", loss


def mark_missed(rows, moves):
    """Tells missed chances from the other mistakes and blunders."""
    for index in range(1, len(rows)):
        row, before = rows[index], rows[index - 1]
        if row["label"] not in ("mistake", "blunder"):
            continue
        sides = [before["share"], row["share"]]
        if not moves[index].white:
            sides = [100 - side for side in sides]
        if before["loss"] >= GIFT and sides[0] >= CHANCE and sides[1] >= NOT_LOST:
            row["label"] = "missed"


def score_text(choice):
    if choice.mate is not None:
        sign = "" if choice.score > 0 else "−"
        return f"{sign}M{choice.mate}" if choice.mate else "mate"
    return f"{choice.score:+.1f}".replace(".", ",").replace("-", "−")


def own_view(move):
    """What the player thought of the position after its move, if the file says."""
    score, _ = replay.judgement(move.comment)
    if score is None:
        return None
    mate = re.match(r"[+-]?M(\d+)", move.comment)
    score = score if move.white else -score
    return {
        "score": score_text(Choice(score, int(mate[1]) if mate else None, [])),
        "share": round(100 * replay.white_share(score), 1),
        "depth": int(re.search(r"/(\d+) ", move.comment)[1]),
    }


def add_own_views(data, moves):
    """Puts them in a review, with how far they were from the engine's."""
    distances = {"white": [], "black": []}
    for row, move in zip(data["moves"], moves):
        row["own"] = own_view(move)
        if row["own"]:
            distance = abs(row["own"]["share"] - row["share"])
            distances["white" if move.white else "black"].append(distance)
    data["distance"] = {
        side: round(sum(values) / len(values), 1) if values else None
        for side, values in distances.items()
    }
    return data


def opinions(game, moves, positions, forced=None):
    """What one engine thinks of each move, and the accuracy it gives each side."""
    result = re.search(r'(?m)^\[Result "(.*)"\]', game)
    scores = [choices[0].score for choices in positions]
    texts = [score_text(choices[0]) for choices in positions]
    if result and result[1] == "1/2-1/2":
        # The engine cannot tell that the game ended here, by a repetition or
        # the 50-move rule, and would judge the position as if it went on.
        scores[-1], texts[-1] = 0.0, "0,0"
    rows, totals = [], {True: [], False: []}
    for index, move in enumerate(moves):
        choices = positions[index]
        chosen = move.comment == "book"
        if chosen:
            label, loss = "book", 0.0
        else:
            previous = moves[index - 1] if index else None
            only = forced[index] if forced else None
            label, loss = judge(move, previous, choices, scores[index + 1], only)
            if label != "forced":
                totals[move.white].append(accuracy(loss))
        best = choices[0].line
        rows.append(
            {
                "label": label,
                "loss": round(100 * loss, 1),
                "share": round(100 * replay.white_share(scores[index + 1]), 1),
                "score": texts[index + 1],
                "best": [replay.square(best[0][:2]), replay.square(best[0][2:4])]
                if best and best[0] != move.uci and not chosen
                else None,
                "line": line_to_san(move.before, move.white, best),
                "bestScore": texts[index],
            }
        )
    mark_missed(rows, moves)
    return {
        "startShare": round(100 * replay.white_share(scores[0]), 1),
        "startScore": texts[0],
        "moves": rows,
        "accuracy": {
            side: round(sum(values) / len(values), 1) if values else None
            for side, values in (("white", totals[True]), ("black", totals[False]))
        },
    }


def review(game, positions):
    """Everything the page shows, except the names of the players."""
    moves = read_moves(game)
    data = opinions(game, moves, positions)
    for row, move in zip(data["moves"], moves):
        row["san"], row["white"], row["board"] = move.san, move.white, move.after
        row["squares"] = [replay.square(move.uci[:2]), replay.square(move.uci[2:4])]
    fen = re.search(r'(?m)^\[FEN "(.*)"\]', game)
    data["start"] = replay.start(game)[0]
    data["firstNumber"] = int(fen[1].split()[5]) if fen and len(fen[1].split()) > 5 else 1
    data["also"] = []
    return add_own_views(data, moves)


def add_analysts(data, game, analysts, args):
    """Reviews the game again with other engines, except what is already there."""
    done = {(view["name"], view["source"]): view for view in data.get("also", [])}
    data["also"] = []
    for name, path in analysts:
        source = f"{pathlib.Path(path).name}, {args.nodes} nós"
        view = done.get((name, source))
        if view is None:
            moves = read_moves(game)
            positions, _ = analyse(game, path, args.nodes, args.workers, args.cpus)
            # The main engine knows which moves were the only legal ones.
            forced = [row["label"] == "forced" for row in data["moves"]]
            view = opinions(game, moves, positions, forced)
            view["name"], view["source"] = name, source
        data["also"].append(view)


def short(player):
    """The name without the authors that some engines add to it."""
    return re.sub(r" by .*", "", player)


def page(tags, data, source):
    white, black = short(tags.get("White", "Brancas")), short(tags.get("Black", "Pretas"))
    players = f"{white} × {black}"
    data = dict(
        data,
        white=white,
        black=black,
        result=tags.get("Result", "*"),
        source=source,
    )
    # "</script>" inside a name must not end the script.
    text = json.dumps(data, ensure_ascii=False).replace("<", "\\u003c")
    template = string.Template(PAGE.read_text(encoding="utf-8"))
    return template.substitute(title=html.escape(players), data=text)


def saved(path, source, game):
    """What an earlier review wrote, if it was the same review."""
    if not path.exists():
        return None
    found = re.search(r"(?m)^const game = (.*);$", path.read_text(encoding="utf-8"))
    data = json.loads(found[1]) if found else {}
    moves = read_moves(game)
    played = [move.san for move in moves]
    same = data.get("source") == source and [m["san"] for m in data["moves"]] == played
    if not same:
        return None
    for view in [data, *data.get("also", [])]:
        mark_missed(view["moves"], moves)  # Pages from before this class existed.
    return add_own_views(data, moves)


def describe(engine, nodes):
    count = f"{nodes:,}".replace(",", ".")
    return f"Análise: {engine}, {count} nós por posição."


def engine_options(parser, nodes):
    parser.add_argument("--engine", default="stockfish", help="a strong UCI engine")
    parser.add_argument("--nodes", type=int, default=nodes, help="per position")
    parser.add_argument("--workers", type=int, default=4, help="positions at a time")
    parser.add_argument("--cpus", help='where the engine runs, like "8,9,10,11"')
    parser.add_argument(
        "--also", action="append", default=[], metavar="NAME=PATH", help="another analyst"
    )


def find_engine(parser, args):
    path = shutil.which(os.path.expanduser(args.engine))
    if path is None:
        parser.error(f"engine not found: {args.engine}")
    return path


def find_analysts(parser, args):
    found = []
    for text in args.also:
        name, _, path = text.rpartition("=")
        path = shutil.which(os.path.expanduser(path))
        if not name or path is None:
            parser.error(f"--also needs NAME=PATH, with an engine: {text}")
        found.append((name, path))
    return found


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("pgn", type=pathlib.Path)
    parser.add_argument("--game", type=int, default=1, help="place in the file, from 1")
    engine_options(parser, 300_000)
    parser.add_argument("--out", type=pathlib.Path, help="the page to write")
    args = parser.parse_args()
    path, analysts = find_engine(parser, args), find_analysts(parser, args)
    games = pgn.read_games(args.pgn)
    if not 1 <= args.game <= len(games):
        parser.error(f"--game must be from 1 to {len(games)}")
    tags, game = games[args.game - 1]
    if not read_moves(game):
        parser.error("this game has no moves")

    positions, engine = analyse(game, path, args.nodes, args.workers, args.cpus)
    data = review(game, positions)
    add_analysts(data, game, analysts, args)
    out = args.out
    if out is None:
        out = matches.ROOT / f"matches/reviews/{args.pgn.resolve().parent.name}"
        out = out / f"{args.pgn.stem}-{args.game}.html"
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(page(tags, data, describe(engine, args.nodes)), encoding="utf-8")
    print(out)


if __name__ == "__main__":
    main()
