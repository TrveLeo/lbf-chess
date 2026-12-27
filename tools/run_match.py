#!/usr/bin/env python3
"""Plays a match between two engine binaries with fastchess and checks it.

Example:
    tools/run_match.py --new NEW --base OLD --games 200 --out matches/name

Fails if any game ended by crash, illegal move or loss on time.
"""

import argparse
import collections
import datetime
import hashlib
import json
import math
import pathlib
import platform
import shutil
import subprocess
import sys

import pgn

ROOT = pathlib.Path(__file__).resolve().parent.parent
CLEAN_ENDINGS = {"normal", "adjudication"}


def describe(binary):
    """Name, as the engine reports it, and checksum."""
    run = subprocess.run(
        [binary], stdin=subprocess.DEVNULL, capture_output=True, text=True, check=True
    )
    digest = hashlib.sha256(binary.read_bytes()).hexdigest()
    return {"path": str(binary), "id": run.stdout.splitlines()[0], "sha256": digest}


def processor():
    try:
        info = pathlib.Path("/proc/cpuinfo").read_text()
        return next(
            line.split(":", 1)[1].strip()
            for line in info.splitlines()
            if line.startswith("model name")
        )
    except (OSError, StopIteration):
        return platform.processor() or platform.machine()


def git_state():
    def git(*args):
        return subprocess.run(
            ["git", *args], cwd=ROOT, capture_output=True, text=True, check=True
        ).stdout.strip()

    return {"commit": git("rev-parse", "HEAD"), "dirty": bool(git("status", "--short"))}


def elo(score):
    return -400 * math.log10(1 / score - 1)


def estimate_elo(pair_scores):
    """Elo and its 95% interval from the points (0 to 2) of each game pair.

    Pairs, not games, are the independent samples: both games of a pair share
    the opening. Bounds that cannot be computed are None.
    """
    count = len(pair_scores)
    mean = sum(pair_scores) / count / 2
    variance = sum((score / 2 - mean) ** 2 for score in pair_scores) / max(count - 1, 1)
    margin = 1.96 * math.sqrt(variance / count)
    values = (mean, mean - margin, mean + margin)
    return [round(elo(v), 1) if 0 < v < 1 else None for v in values]


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--new", type=pathlib.Path, required=True)
    parser.add_argument("--base", type=pathlib.Path, required=True)
    parser.add_argument("--games", type=int, default=200, help="even number")
    parser.add_argument("--out", type=pathlib.Path, required=True, help="new folder")
    parser.add_argument("--depth", type=int, help="fixed depth instead of a clock")
    parser.add_argument("--tc", default="5+0.05", help="clock: seconds+increment")
    parser.add_argument("--seed", type=int, default=1)
    parser.add_argument("--fastchess", default="fastchess")
    parser.add_argument(
        "--cpus", help="CPUs to use, one game each, e.g. 0,2,4,6 (Linux only)"
    )
    parser.add_argument(
        "--openings", type=pathlib.Path, default=ROOT / "tools/openings.pgn"
    )
    args = parser.parse_args()
    if args.games < 2 or args.games % 2:
        parser.error("--games must be even: each opening is played with both colors")
    fastchess = shutil.which(args.fastchess)
    if fastchess is None:
        parser.error(f"fastchess not found: {args.fastchess}")

    new, base = describe(args.new.resolve()), describe(args.base.resolve())
    args.out.mkdir(parents=True)  # Never overwrite an earlier match.
    games_file = args.out.resolve() / "games.pgn"
    same_name = new["id"] == base["id"]
    limit = [f"depth={args.depth}"] if args.depth else [f"tc={args.tc}"]
    cpus = args.cpus.split(",") if args.cpus else []
    command = [
        *(["taskset", "-c", args.cpus] if cpus else []),
        fastchess,
        "-engine", f"cmd={new['path']}", f"name={new['id']}{' (A)' if same_name else ''}",
        "-engine", f"cmd={base['path']}", f"name={base['id']}{' (B)' if same_name else ''}",
        "-each", *limit,
        "-rounds", str(args.games // 2), "-repeat",
        "-concurrency", str(max(len(cpus), 1)),
        "-openings", f"file={args.openings.resolve()}", "format=pgn", "order=random",
        "-srand", str(args.seed),
        "-pgnout", f"file={games_file}",
        "-recover",
    ]  # fmt: skip
    setup = {
        "started": datetime.datetime.now().astimezone().isoformat(timespec="seconds"),
        "new": new,
        "base": base,
        "repository": git_state(),
        "processor": processor(),
        "command": command,
    }
    (args.out / "setup.json").write_text(json.dumps(setup, indent=2) + "\n")

    with open(args.out / "fastchess.log", "w") as log:
        subprocess.run(command, cwd=args.out, stdout=log, stderr=log, check=True)

    games = pgn.read_games(games_file)
    results = collections.Counter()
    pairs = collections.defaultdict(float)
    for tags, _ in games:
        if tags["Result"] == "1/2-1/2":
            results["draws"] += 1
            pairs[tags["Round"]] += 0.5
        else:
            winner = tags["White" if tags["Result"] == "1-0" else "Black"]
            won = winner == command[command.index("-engine") + 2].removeprefix("name=")
            results["wins" if won else "losses"] += 1
            pairs[tags["Round"]] += won
    endings = collections.Counter(tags.get("Termination", "?") for tags, _ in games)
    value, low, high = estimate_elo(list(pairs.values()))
    summary = {
        "games": len(games),
        "new_wins": results["wins"],
        "draws": results["draws"],
        "new_losses": results["losses"],
        "elo": value,
        "elo_95_low": low,
        "elo_95_high": high,
        "endings": dict(endings),
    }
    (args.out / "summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    print(json.dumps(summary, indent=2))

    problems = {end: n for end, n in endings.items() if end not in CLEAN_ENDINGS}
    if problems or len(games) != args.games:
        sys.exit(f"match has problems: {problems}, {len(games)} of {args.games} games")


if __name__ == "__main__":
    main()
