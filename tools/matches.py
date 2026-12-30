"""Playing matches with fastchess and reading their results."""

import collections
import dataclasses
import hashlib
import pathlib
import platform
import re
import shutil
import subprocess

import pgn

ROOT = pathlib.Path(__file__).resolve().parent.parent
OPENINGS = ROOT / "tools/openings.pgn"
CLEAN_ENDINGS = {"normal", "adjudication"}


def git(*args):
    return subprocess.run(
        ["git", *args], cwd=ROOT, capture_output=True, text=True, check=True
    ).stdout.strip()


def output(*command):
    return subprocess.run(
        command, stdin=subprocess.DEVNULL, capture_output=True, text=True, check=True
    ).stdout.strip()


def sha256(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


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


def find_fastchess(parser, name):
    path = shutil.which(name)
    if path is None:
        parser.error(f"fastchess not found: {name}")
    return path


def option_settings(options):
    """fastchess settings for UCI options, which spell booleans in lower case."""
    return [
        f"option.{name}={str(value).lower() if isinstance(value, bool) else value}"
        for name, value in options.items()
    ]


def command(fastchess, engines, rounds, seed, openings, games_file, cpus=None, sprt=None):
    """`engines` are two (name, binary, extra settings); the first is the new one.

    Each round is a pair of games with the same opening and swapped colors.
    `cpus` is a list like "0,2,4,6": one game runs on each.
    """
    line = ["taskset", "-c", cpus] if cpus else []
    line.append(fastchess)
    for name, binary, settings in engines:
        line += ["-engine", f"cmd={binary}", f"name={name}", *settings]
    line += [
        "-each", "proto=uci",
        "-rounds", str(rounds), "-repeat",
        "-concurrency", str(len(cpus.split(",")) if cpus else 1),
        "-openings", f"file={openings}", "format=pgn", "order=random",
        "-srand", str(seed),
        "-pgnout", f"file={games_file}",
        "-recover",
    ]  # fmt: skip
    if sprt:
        # The default model measures another kind of Elo.
        line += ["-sprt", *(f"{k}={v}" for k, v in sprt.items()), "model=logistic"]
    return line


def elo_history(log):
    """Games played, Elo and 95% margin in each summary of a fastchess log."""
    # The first summaries may say "nan" or "inf"; those are left out.
    summary = r"^Elo: (-?[\d.]+) \+/- ([\d.]+),.*\n.*\nGames: (\d+),"
    found = re.findall(summary, log, re.MULTILINE)
    return [(int(games), float(elo), float(margin)) for elo, margin, games in found]


def tally(log):
    """The score of a fastchess log, game by game, for the first engine.

    Its name, the wins, draws and losses so far and the games planned, or None
    before the first summary, which is what tells the engines apart.
    """
    names = re.search(r"^Results of (.+) vs (.+) \(", log, re.MULTILINE)
    planned = re.search(r"^Started game \d+ of (\d+) ", log, re.MULTILINE)
    if not (names and planned):
        return None
    finished = r"^Finished game \d+ \((.+) vs .+\): (1-0|0-1|1/2-1/2) "
    counts = collections.Counter()
    for white, result in re.findall(finished, log, re.MULTILINE):
        if result == "1/2-1/2":
            counts["draw"] += 1
        else:
            won = (result == "1-0") == (white == names[1])
            counts["win" if won else "loss"] += 1
    return names[1], counts["win"], counts["draw"], counts["loss"], int(planned[1])


def sprt_history(log):
    """The evidence in each summary of a fastchess log, when it runs an SPRT.

    Each item has the games played, the log-likelihood ratio, the two values
    that end the test and the two Elo differences being compared.
    """
    value = r"(-?[\d.]+)"
    summary = (
        rf"^Games: (\d+),.*\n(?:Ptnml.*\n)?"
        rf"LLR: {value} .*?\({value}, {value}\) \[{value}, {value}\]"
    )
    found = re.findall(summary, log, re.MULTILINE)
    return [(int(games), *map(float, values)) for games, *values in found]


def play(line, folder, sample=None, every=30):
    """Runs fastchess. `sample` is called with its process id every few seconds."""
    with open(folder / "fastchess.log", "w") as log:
        with subprocess.Popen(line, cwd=folder, stdout=log, stderr=log) as process:
            while process.poll() is None:
                try:
                    process.wait(timeout=every if sample else None)
                except subprocess.TimeoutExpired:
                    sample(process.pid)
    if process.returncode:
        raise subprocess.CalledProcessError(process.returncode, line)


@dataclasses.dataclass
class Results:
    wins: int
    draws: int
    losses: int
    # Points of the new engine in each complete pair, in the order they ended.
    pairs: list
    endings: dict

    @property
    def games(self):
        return self.wins + self.draws + self.losses

    @property
    def problems(self):
        """Crashes, illegal moves and losses on time."""
        return {end: n for end, n in self.endings.items() if end not in CLEAN_ENDINGS}


def read_results(games_file, new_name):
    points = []
    pairs = []
    open_pairs = {}
    endings = collections.Counter()
    for tags, _ in pgn.read_games(games_file):
        endings[tags.get("Termination", "?")] += 1
        if tags["Result"] == "1/2-1/2":
            score = 0.5
        else:
            winner = tags["White" if tags["Result"] == "1-0" else "Black"]
            score = 1 if winner == new_name else 0
        points.append(score)
        number = tags["Round"]
        if number in open_pairs:
            pairs.append(open_pairs.pop(number) + score)
        else:
            open_pairs[number] = score
    return Results(
        wins=points.count(1),
        draws=points.count(0.5),
        losses=points.count(0),
        pairs=pairs,
        endings=dict(endings),
    )
