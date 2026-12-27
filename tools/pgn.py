"""Minimal reading of PGN files with several games."""

import re


def read_games(path):
    """Returns a list of (tags, full text), one per game."""
    text = path.read_text(encoding="utf-8")
    games = []
    for part in re.split(r"(?m)^(?=\[Event )", text):
        if part.strip():
            tags = dict(re.findall(r'(?m)^\[(\w+) "(.*)"\]$', part))
            games.append((tags, part.strip() + "\n"))
    return games
