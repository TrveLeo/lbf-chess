#!/usr/bin/env python3
"""Plays a quick match between two engine binaries and checks it.

Example:
    tools/run_match.py --new NEW --base OLD --games 200 --out matches/name

Fails if any game ended by crash, illegal move or loss on time. To decide
whether a technique makes the engine stronger, use run_experiment.py.
"""

import argparse
import datetime
import json
import pathlib
import sys

import matches
import stats


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--new", type=pathlib.Path, required=True)
    parser.add_argument("--base", type=pathlib.Path, required=True)
    parser.add_argument(
        "--new-options", nargs="*", default=[], metavar="NAME=VALUE",
        help="UCI options of the new engine only, e.g. History=true",
    )  # fmt: skip
    parser.add_argument("--games", type=int, default=200, help="even number")
    parser.add_argument("--out", type=pathlib.Path, required=True, help="new folder")
    parser.add_argument("--depth", type=int, help="fixed depth instead of a clock")
    parser.add_argument("--tc", default="5+0.05", help="clock: seconds+increment")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--fastchess", default="fastchess")
    parser.add_argument(
        "--cpus", help="CPUs to use, one game each, e.g. 0,2,4,6 (Linux only)"
    )
    parser.add_argument("--openings", type=pathlib.Path, default=matches.OPENINGS)
    args = parser.parse_args()
    if args.games < 2 or args.games % 2:
        parser.error("--games must be even: each opening is played with both colors")
    fastchess = matches.find_fastchess(parser, args.fastchess)

    binaries = [args.new.resolve(), args.base.resolve()]
    names = [matches.output(binary).splitlines()[0] for binary in binaries]
    if names[0] == names[1]:
        names = [f"{names[0]} (A)", f"{names[1]} (B)"]
    new_options = [f"option.{option}" for option in args.new_options]
    limit = f"depth={args.depth}" if args.depth else f"tc={args.tc}"
    args.out.mkdir(parents=True)  # Never overwrite an earlier match.
    games_file = args.out.resolve() / "games.pgn"
    line = matches.command(
        fastchess,
        [
            (names[0], binaries[0], [limit, *new_options]),
            (names[1], binaries[1], [limit]),
        ],
        rounds=args.games // 2,
        seed=args.seed,
        openings=args.openings.resolve(),
        games_file=games_file,
        cpus=args.cpus,
    )
    setup = {
        "started": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "engines": [
            {"id": name, "path": str(binary), "sha256": matches.sha256(binary)}
            for name, binary in zip(names, binaries)
        ],
        "commit": matches.git("rev-parse", "HEAD"),
        "uncommitted_changes": bool(matches.git("status", "--short")),
        "processor": matches.processor(),
        "command": line,
    }
    (args.out / "setup.json").write_text(json.dumps(setup, indent=2) + "\n")

    matches.play(line, args.out)

    results = matches.read_results(games_file, names[0])
    value, low, high = stats.estimate_elo(results.pairs)
    summary = {
        "games": results.games,
        "new_wins": results.wins,
        "draws": results.draws,
        "new_losses": results.losses,
        "elo": value,
        "elo_95_low": low,
        "elo_95_high": high,
        "endings": results.endings,
    }
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))
    if results.problems or results.games != args.games:
        sys.exit(
            f"match has problems: {results.problems}, "
            f"{results.games} of {args.games} games"
        )


if __name__ == "__main__":
    main()
