"""Statistics of matches played in pairs of games.

Pairs, not games, are the independent samples: both games of a pair share the
opening. A pair is worth 0 to 2 points for the first engine, in halves.
"""

import collections
import math

PAIR_POINTS = (0, 0.5, 1, 1.5, 2)


def elo(score):
    """Elo difference that gives this average score per game."""
    return -400 * math.log10(1 / score - 1)


def expected_score(difference):
    return 1 / (1 + 10 ** (-difference / 400))


def estimate_elo(pairs):
    """Elo and its 95% interval. Values that cannot be computed are None."""
    count = len(pairs)
    mean = sum(pairs) / count / 2
    variance = sum((points / 2 - mean) ** 2 for points in pairs) / max(count - 1, 1)
    margin = 1.96 * math.sqrt(variance / count)
    values = (mean, mean - margin, mean + margin)
    return [round(elo(v), 1) if 0 < v < 1 else None for v in values]


def standard_error(pairs):
    """Standard error of the total points of a match."""
    count = len(pairs)
    mean = sum(pairs) / count
    return math.sqrt(count * sum((p - mean) ** 2 for p in pairs) / max(count - 1, 1))


def equilibrium(levels):
    """Strength at which a ladder of opponents would be tied, and its 95% interval.

    `levels` gives the pairs played against each opponent, by its rating. None if
    every game was won or every game was lost.
    """
    games = {level: 2 * len(pairs) for level, pairs in levels.items()}
    points = sum(sum(pairs) for pairs in levels.values())
    if not 0 < points < sum(games.values()):
        return None

    def expected(strength):
        return sum(n * expected_score(strength - level) for level, n in games.items())

    # The most likely strength is the one expected to make these points.
    low, high = min(levels) - 4000, max(levels) + 4000
    for _ in range(100):
        middle = (low + high) / 2
        low, high = (middle, high) if expected(middle) < points else (low, middle)
    slope = expected(middle + 0.5) - expected(middle - 0.5)
    # The spread comes from the pairs, so that it does not assume independent games.
    error = math.sqrt(sum(standard_error(p) ** 2 for p in levels.values())) / slope
    return [round(middle + x * 1.96 * error) for x in (0, -1, 1)]


def count_pairs(pairs):
    """How many pairs scored 0, 0.5, 1, 1.5 and 2 points."""
    counts = collections.Counter(pairs)
    return [counts[points] for points in PAIR_POINTS]


def likeliest(frequencies, mean):
    """The distribution closest to the observed one that has this mean score."""
    scores = [points / 2 for points in PAIR_POINTS]

    def tilted(x):
        return [f / (1 + x * (s - mean)) for f, s in zip(frequencies, scores)]

    # The mean of the tilted distribution falls as x grows; bisect for the x
    # that gives the wanted mean, inside the range that keeps weights positive.
    low, high = -1 / (1 - mean), 1 / mean
    for _ in range(100):
        middle = (low + high) / 2
        excess = sum(w * (s - mean) for w, s in zip(tilted(middle), scores))
        low, high = (middle, high) if excess > 0 else (low, middle)
    return tilted((low + high) / 2)


def log_likelihood_ratio(pairs, elo0, elo1):
    """Evidence for elo1 over elo0, from a generalized likelihood ratio."""
    # A tiny count for unseen results keeps the ratio finite.
    counts = [count or 0.001 for count in count_pairs(pairs)]
    total = sum(counts)
    frequencies = [count / total for count in counts]
    under0 = likeliest(frequencies, expected_score(elo0))
    under1 = likeliest(frequencies, expected_score(elo1))
    return sum(n * math.log(p1 / p0) for n, p0, p1 in zip(counts, under0, under1))


def sprt_bounds(alpha, beta):
    """The test accepts elo0 below the first value and elo1 above the second."""
    return math.log(beta / (1 - alpha)), math.log((1 - beta) / alpha)
