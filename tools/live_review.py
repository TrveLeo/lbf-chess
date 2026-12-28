"""Reviewing games in the background, while tools/watch.py shows another one."""

import json
import pathlib
import threading

import review


def players(folder):
    """The engines of a match, as fastchess recorded them: (name, path, options)."""
    try:
        config = json.loads((folder / "config.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return []
    return [
        (engine["name"], engine["cmd"], [tuple(option) for option in engine["options"]])
        for engine in config.get("engines", [])
    ]


def review_all(game, main, analysts, nodes, workers):
    """The review by the main engine, with the opinions of the players."""
    positions, name = review.analyse(game, main, nodes, workers)
    data = review.review(game, positions)
    data["name"] = name
    forced = [row["label"] == "forced" for row in data["moves"]]
    for name, path, options in analysts:
        if pathlib.Path(path) == pathlib.Path(main):
            continue  # It already gave its opinion.
        positions, _ = review.analyse(game, path, nodes, workers, options=options)
        view = review.opinions(game, review.read_moves(game), positions, forced)
        view["name"] = review.short(name)
        data["also"].append(view)
    return data


class Reviewer:
    """Keeps one reviewed game ready, so that the next one starts at once."""

    def __init__(self, main, nodes, workers, find_game):
        """`find_game` gives the latest (tags, text) of a PGN file, or None."""
        self.main, self.nodes, self.workers = main, nodes, workers
        self.find_game = find_game
        self.thread, self.ready, self.last, self.error = None, None, None, ""

    def prepare(self, path):
        """Starts to review the latest game, unless there is work under way."""
        if self.ready or self.thread and self.thread.is_alive():
            return
        self.thread = threading.Thread(target=self.work, args=(path,), daemon=True)
        self.thread.start()

    def work(self, path):
        try:
            found = self.find_game(path)
            if found is None or found[1] == self.last:
                return
            self.last = found[1]
            analysts = players(path.parent)
            data = review_all(found[1], self.main, analysts, self.nodes, self.workers)
            self.ready, self.error = (path, found, data), ""
        except Exception as error:  # The window shows it and tries the next game.
            self.error = f"Análise falhou: {error or type(error).__name__}"

    def take(self, path):
        """The reviewed game, once: ((tags, text), review), or None."""
        ready, self.ready = self.ready, None
        # The window may have moved to another match in the meantime.
        return ready[1:] if ready and ready[0] == path else None
