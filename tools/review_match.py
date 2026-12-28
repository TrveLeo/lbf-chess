#!/usr/bin/env python3
"""Reviews the games of a match and shows in which phase each side errs most.

Example:
    tools/review_match.py matches/name --engine PATH/stockfish --cpus 8,9,10,11

It writes one page per game, like tools/review.py, and one for the whole match,
index.html. Games already reviewed with the same engine and --nodes are not
analysed again, so it can be stopped and continued; delete the folder to start
over. Page text is in Portuguese.
"""

import argparse
import html
import json
import pathlib
import random
import string

import matches
import pgn
import review

PAGE = pathlib.Path(__file__).with_name("review_match.html")
PHASES = ["opening", "middlegame", "endgame"]
OPENING = 24  # Half-moves, counting those chosen for the match.
ENDGAME = 6  # Pieces left, without kings and pawns.
# With less than this to win or to lose, errors hardly show, so the moves of
# decided positions stay out of the averages.
CONTESTED = 10, 90
LOST = 25  # A side below this chance, until the end, has lost its way.
ERRORS = {"mistake", "missed", "blunder"}
WORST = 10
SAMPLES = 1000


def phase(board, index, from_the_start):
    pieces = sum(piece not in ".PpKk" for piece in board)
    if pieces <= ENDGAME:
        return "endgame"
    return "opening" if from_the_start and index < OPENING else "middlegame"


def judged(data):
    """The moves that say something about each side: (phase, move, index)."""
    from_the_start = data["start"] == review.replay.START
    board, before = data["start"], data["startShare"]
    result = []
    for index, move in enumerate(data["moves"]):
        contested = CONTESTED[0] <= before <= CONTESTED[1]
        if contested and move["label"] not in ("book", "forced"):
            result.append((phase(board, index, from_the_start), move, index))
        board, before = move["board"], move["share"]
    return result


def turning_point(data):
    """The side that got lost for good, and the phase in which it did."""
    shares = [data["startShare"], *(move["share"] for move in data["moves"])]
    boards = [data["start"], *(move["board"] for move in data["moves"])]
    for side, chance in (("white", shares), ("black", [100 - s for s in shares])):
        if chance[-1] >= LOST or chance[0] < LOST:
            continue
        index = max(i for i, value in enumerate(chance) if value >= LOST)
        return side, phase(boards[index], index, boards[0] == review.replay.START)
    return None


def interval(groups):
    """95% interval of the mean loss. Moves of a game go together: `groups`."""
    groups = [group for group in groups if group]
    if len(groups) < 2:
        return None
    generator = random.Random(1)
    means = []
    for _ in range(SAMPLES):
        chosen = generator.choices(groups, k=len(groups))
        means.append(sum(map(sum, chosen)) / sum(map(len, chosen)))
    means.sort()
    return [round(means[int(SAMPLES * part)], 1) for part in (0.025, 0.975)]


def summarize(games):
    """`games` has, for each one, what review.review returns plus the names."""
    players = []
    for data in games:
        for name in (data["white"], data["black"]):
            if name not in players:
                players.append(name)
    found = {(player, part): [[] for _ in games] for player in players for part in PHASES}
    lost = {key: 0 for key in found}
    worst = {player: [] for player in players}
    for number, data in enumerate(games):
        for part, move, index in judged(data):
            player = data["white" if move["white"] else "black"]
            found[player, part][number].append(move)
            worst[player].append((move["loss"], number, index))
        turn = turning_point(data)
        if turn:
            lost[data[turn[0]], turn[1]] += 1

    rows = []
    for player in players:
        for part in PHASES:
            groups = found[player, part]
            moves = [move for group in groups for move in group]
            if not moves:
                continue
            losses = [[move["loss"] for move in group] for group in groups]
            rows.append(
                {
                    "player": player,
                    "phase": part,
                    "moves": len(moves),
                    "games": sum(map(bool, groups)),
                    "loss": round(sum(map(sum, losses)) / len(moves), 1),
                    "interval": interval(losses),
                    "errors": round(
                        100 * sum(m["label"] in ERRORS for m in moves) / len(moves), 1
                    ),
                    "lost": lost[player, part],
                }
            )
    return {
        "players": players,
        "rows": rows,
        "games": [
            {key: data[key] for key in ("number", "white", "black", "result", "accuracy", "page")}
            | {"moves": (len(data["moves"]) + 1) // 2}
            for data in games
        ],
        "worst": {
            player: [
                {
                    "game": games[number]["number"],
                    "ply": index + 1,
                    "page": games[number]["page"],
                    "san": games[number]["moves"][index]["san"],
                    "white": games[number]["moves"][index]["white"],
                    "label": games[number]["moves"][index]["label"],
                    "number": move_number(games[number], index),
                    "loss": loss,
                    "better": games[number]["moves"][index]["line"][:1],
                    "from": games[number]["moves"][index]["bestScore"],
                    "to": games[number]["moves"][index]["score"],
                }
                for loss, number, index in sorted(
                    found, key=lambda item: (-item[0], *item[1:])
                )[:WORST]
                if loss > 0
            ]
            for player, found in worst.items()
        },
    }


def move_number(data, index):
    skipped = 0 if data["moves"][0]["white"] else 1
    return data["firstNumber"] + (index + skipped) // 2


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("match", type=pathlib.Path, help="folder with games.pgn, or a PGN")
    parser.add_argument("--games", type=int, help="draw this many games instead of all")
    parser.add_argument("--seed", type=int, default=1, help="of the draw")
    review.engine_options(parser, 100_000)
    parser.add_argument("--out", type=pathlib.Path, help="the folder to write")
    args = parser.parse_args()
    path = review.find_engine(parser, args)
    analysts = review.find_analysts(parser, args)
    source = args.match / "games.pgn" if args.match.is_dir() else args.match
    name = args.match.resolve().name if args.match.is_dir() else args.match.stem
    out = args.out or matches.ROOT / "matches/reviews" / name
    out.mkdir(parents=True, exist_ok=True)

    games = [(i, *game) for i, game in enumerate(pgn.read_games(source), 1)]
    total = len(games)
    games = [game for game in games if review.read_moves(game[2])]
    if args.games and args.games < len(games):
        games = sorted(random.Random(args.seed).sample(games, args.games))
    if not games:
        parser.error("there are no games to review")
    probe = review.Engine(path, args.nodes)
    probe.close()
    origin = review.describe(probe.name, args.nodes)
    reviewed = []
    for done, (number, tags, game) in enumerate(games, 1):
        page = out / f"game-{number}.html"
        data = review.saved(page, origin, game)
        if data is None:
            positions, _ = review.analyse(game, path, args.nodes, args.workers, args.cpus)
            data = review.review(game, positions)
        review.add_analysts(data, game, analysts, args)
        # Written again even if it was saved, so that it has the current look.
        page.write_text(review.page(tags, data, origin), "utf-8")
        data = review.saved(page, origin, game)
        reviewed.append(dict(data, number=number, page=page.name))
        print(f"{done}/{len(games)} {page}", flush=True)

    data = summarize(reviewed)
    data["name"], data["source"] = name, origin
    data["drawn"] = None if len(games) == total else [len(games), total, args.seed]
    (out / "summary.json").write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n")
    text = json.dumps(data, ensure_ascii=False).replace("<", "\\u003c")
    template = string.Template(PAGE.read_text(encoding="utf-8"))
    index = out / "index.html"
    index.write_text(template.substitute(title=html.escape(name), data=text), "utf-8")
    print(index)


if __name__ == "__main__":
    main()
