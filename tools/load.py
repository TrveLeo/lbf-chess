"""How much of the computer other programs used while a match was running."""

import os
import pathlib
import time

PROC = pathlib.Path("/proc")


def busy():
    """Processor time used by everything since the computer started, in seconds."""
    # user, nice, system, idle, iowait, irq, softirq, steal
    times = [int(x) for x in (PROC / "stat").read_text().split("\n")[0].split()[1:9]]
    return (sum(times) - times[3] - times[4]) / os.sysconf("SC_CLK_TCK")


def used_by(root):
    """Processor time used by a process and all its descendants, in seconds."""
    parents, times = {}, {}
    for folder in PROC.iterdir():
        if not folder.name.isdigit():
            continue
        try:
            # The name, in parentheses, may have spaces.
            fields = (folder / "stat").read_text().rpartition(")")[2].split()
        except OSError:
            continue  # It ended meanwhile.
        pid = int(folder.name)
        parents[pid] = int(fields[1])
        # Its own time and that of the children that already ended.
        times[pid] = sum(int(x) for x in fields[11:15])
    total = 0
    for pid, spent in times.items():
        above = pid
        while above != root and above in parents:
            above = parents[above]
        if above == root:
            total += spent
    return total / os.sysconf("SC_CLK_TCK")


class Load:
    """Samples of what the other programs used, in percent of one processor."""

    def __init__(self):
        self.samples = []
        self.last = None

    def sample(self, pid):
        now = time.monotonic(), busy() - used_by(pid)
        if self.last:
            seconds, others = (a - b for a, b in zip(now, self.last))
            self.samples.append(round(max(100 * others / seconds, 0), 1))
        self.last = now


def disturbed(samples, limit, share):
    """If more than `share` of the samples are above `limit`."""
    return sum(sample > limit for sample in samples) > share * len(samples)
