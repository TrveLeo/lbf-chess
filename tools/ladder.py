"""Following a match of run_ladder.py, which has a folder for each level."""

import collections
import dataclasses
import json

import pgn


@dataclasses.dataclass
class Level:
    elo: int
    started: bool
    wins: int
    draws: int
    losses: int
    # In % of the points; None while the levels have no bands.
    reference: float | None
    fail_below: float | None

    @property
    def games(self):
        return self.wins + self.draws + self.losses

    @property
    def share(self):
        """The points so far, in %, or None before the first game ends."""
        if not self.games:
            return None
        return 100 * (self.wins + self.draws / 2) / self.games


@dataclasses.dataclass
class Ladder:
    name: str
    opponent: str
    planned: int  # Games in each level.
    levels: list

    @property
    def games(self):
        return sum(level.games for level in self.levels)


def score(games_file, name):
    """Wins, draws and losses of a player so far."""
    counts = collections.Counter()
    for tags, _ in pgn.read_games(games_file):
        result = tags.get("Result")
        if result == "1/2-1/2":
            counts["draw"] += 1
        elif result in ("1-0", "0-1"):
            won = (result == "1-0") == (tags["White"] == name)
            counts["win" if won else "loss"] += 1
    return counts["win"], counts["draw"], counts["loss"]


class Reader:
    """Reads the same ladder many times, but each file only when it grows."""

    def __init__(self):
        self.scores = {}

    def read(self, folder):
        """The ladder that the folder of one level belongs to, or None."""
        try:
            setup = json.loads((folder / "setup.json").read_text())
            config, command = setup["config"], setup["command"]
            planned, opponent = 2 * config["match"]["pairs"], config["stockfish"]["name"]
            bands = config["level"]
        except (OSError, ValueError, KeyError, TypeError):
            return None  # Another kind of match.
        label, _, playing = folder.name.rpartition("-")
        name = next((x[5:] for x in command if x.startswith("name=")), None)
        # Games set aside have something else after the level.
        if name is None or playing not in {str(level["elo"]) for level in bands}:
            return None
        levels = []
        for band in bands:
            path = folder.with_name(f"{label}-{band['elo']}") / "games.pgn"
            limits = [
                None if key not in band else 100 * band[key] / planned
                for key in ("reference", "fail_below")
            ]
            found = self.score(path, name)
            levels.append(Level(band["elo"], found is not None, *(found or (0, 0, 0)), *limits))
        return Ladder(name, opponent, planned, levels)

    def score(self, path, name):
        try:
            size = path.stat().st_size
        except FileNotFoundError:
            return None
        if self.scores.get(path, (None,))[0] != size:
            self.scores[path] = size, score(path, name)
        return self.scores[path][1]
