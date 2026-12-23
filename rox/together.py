"""Check many crates at once.

Each check runs in its own thread and asks for a build when it needs one. When every check that is still
running waits for a build, one build proves all that they asked for, and Rattle's steps share the cores.
Each crate keeps its own rounds and its own answer, as if it had been checked alone.
"""

import sys
import threading
import time

from . import rattle
from .check import check


class _Rounds:
    def __init__(self, build, running):
        self.build, self.running = build, running
        self.waiting, self.asked, self.results, self.error = {}, 0, {}, None
        self.changed = threading.Condition()
        self.round = 0

    def ask(self, crates):
        with self.changed:
            mine = self.round
            self.waiting |= crates
            self.asked += 1
            self._go_if_ready()
            while self.round == mine:
                self.changed.wait()
            if self.error:
                raise self.error
            return {name: self.results[name] for name in crates}

    def leave(self):
        with self.changed:
            self.running -= 1
            self._go_if_ready()

    def _go_if_ready(self):
        if not self.waiting or self.asked < self.running:
            return
        try:
            self.results, self.error = self.build(self.waiting), None
        except rattle.Unavailable as error:
            self.error = error
        self.waiting, self.asked = {}, 0
        self.round += 1
        self.changed.notify_all()


def saying(build, start):
    """A `build` that says on standard error what each round asks for."""
    def said(crates):
        print(f'{time.time() - start:.0f}s: proving {len(crates)} copies', file=sys.stderr, flush=True)
        return build(crates)
    return said


def check_all(crates, build=rattle.build, ends=None):
    """The report of each crate, or the exception that stopped its check, in the same order. `ends` says which to ask that of."""
    rounds, found = _Rounds(build, len(crates)), [None] * len(crates)

    def one(i):
        try:
            found[i] = check(crates[i], rounds.ask, bool(ends and ends[i]))
        except Exception as error:
            found[i] = error
        finally:
            rounds.leave()

    threads = [threading.Thread(target=one, args=(i,)) for i in range(len(crates))]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    return found
