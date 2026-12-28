"""Following a run of examples/selfplay.rs, which writes one line per batch."""

import dataclasses
import json

RECENT = 20  # Batches used to tell the current pace.
BATCH = 500  # Games, as in examples/selfplay.rs.


@dataclasses.dataclass
class Collection:
    goal: int  # Games to play.
    games: int
    samples: int
    white: int
    draws: int
    black: int
    plies: float  # Average per game.
    depth: float  # Average per search.
    pieces: list  # Samples by number of pieces, from 0 to 32.
    scores: list  # Samples by score in pawns, from -10 to +10, White's side.
    speeds: list  # Games played so far and samples per hour, batch by batch.
    seconds_per_game: float  # In the latest batches.

    @property
    def finished(self):
        return self.games >= self.goal

    def seconds_left(self, since_last_batch=0):
        """Time to the end, `since_last_batch` seconds after the last line."""
        left = (self.goal - self.games) * self.seconds_per_game
        # A batch that takes longer than expected does not count as finished.
        last = min(since_last_batch, BATCH * self.seconds_per_game)
        return max(left - last, 0)


def json_lines(text):
    """The objects in a file that may still be growing."""
    for line in text.splitlines():
        try:
            yield json.loads(line)
        except ValueError:  # Half a line.
            continue


def read(text):
    """The state of the run from its progress.jsonl, or `None` if it is empty."""
    # A batch that was played again replaces the first one.
    batches = {batch["first"]: batch for batch in json_lines(text)}
    if not batches:
        return None
    rows = list(batches.values())

    def total(name):
        return sum(row[name] for row in rows)

    def columns(name):
        return [sum(column) for column in zip(*(row[name] for row in rows))]

    speeds, games = [], 0
    for row in rows:
        games += row["games"]
        speeds.append((games, 3600 * row["samples"] / max(row["seconds"], 0.1)))
    recent = rows[-RECENT:]
    return Collection(
        goal=rows[-1]["goal"],
        games=games,
        samples=total("samples"),
        white=total("white"),
        draws=total("draws"),
        black=total("black"),
        plies=total("plies") / games,
        depth=sum(row["depth"] * row["games"] for row in rows) / games,
        pieces=columns("pieces"),
        scores=columns("scores"),
        speeds=speeds,
        seconds_per_game=sum(row["seconds"] for row in recent)
        / sum(row["games"] for row in recent),
    )
