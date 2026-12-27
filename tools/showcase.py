#!/usr/bin/env python3
"""Draws one pair of games from a match, to be shown to the public.

Both games of a pair start from the same position, with colors swapped. The
draw is seeded, so nobody picks the nicest games by hand. Long games are left
out because game review sites refuse them; draw.json records every filter.

Example:
    tools/showcase.py matches/name --seed 1
"""

import argparse
import collections
import json
import pathlib
import random
import re
import sys

import pgn

KEPT_TAGS = ("Event", "Date", "Round", "White", "Black", "Result", "SetUp", "FEN")


def clean(tags, text):
    """Keeps the main tags and the moves, without the engines' comments."""
    moves = text.split("\n\n", 1)[1]
    moves = " ".join(re.sub(r"\{[^}]*\}", "", moves).split())
    header = "".join(f'[{name} "{tags[name]}"]\n' for name in KEPT_TAGS if name in tags)
    return f"{header}\n{moves}\n"


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("match", type=pathlib.Path, help="folder made by run_match.py")
    parser.add_argument("--seed", type=int, required=True)
    parser.add_argument(
        "--max-moves", type=int, default=75, help="leave out longer games"
    )
    parser.add_argument(
        "--decided", action="store_true", help="leave out pairs with a drawn game"
    )
    parser.add_argument("--name", default="showcase", help="folder to create")
    args = parser.parse_args()

    def allowed(tags):
        short = int(tags["PlyCount"]) <= 2 * args.max_moves
        return short and not (args.decided and tags["Result"] == "1/2-1/2")

    pairs = collections.defaultdict(list)
    for tags, text in pgn.read_games(args.match / "games.pgn"):
        pairs[int(tags["Round"])].append((tags, text))
    complete = sorted(number for number, games in pairs.items() if len(games) == 2)
    eligible = [n for n in complete if all(allowed(tags) for tags, _ in pairs[n])]
    if not eligible:
        sys.exit("no pair of games passes the filters")
    chosen = random.Random(args.seed).choice(eligible)

    out = args.match / args.name
    out.mkdir()  # Never overwrite an earlier draw.
    names = []
    for number, (tags, text) in enumerate(pairs[chosen], start=1):
        name = f"game-{number}.pgn"
        (out / name).write_text(clean({**tags, "Event": "LBF Chess showcase"}, text))
        names.append(name)
        print(f"{out / name}: {tags['White']} vs {tags['Black']}, {tags['Result']}")
    draw = {
        "seed": args.seed,
        "max_moves": args.max_moves,
        "decided_only": args.decided,
        "pairs": len(complete),
        "eligible_pairs": len(eligible),
        "round": chosen,
        "games": names,
    }
    (out / "draw.json").write_text(json.dumps(draw, indent=2) + "\n")


if __name__ == "__main__":
    main()
