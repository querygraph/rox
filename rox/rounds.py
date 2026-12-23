"""Run several checks at once, and share their builds.

Each check runs in its own thread and asks for a build when it needs one. When every check that is still
running waits for a build, one build proves all that they asked for, and Rattle's steps share the cores.
Each check keeps its own rounds and its own answer, as if it had run alone.
"""

import threading


class _Rounds:
    def __init__(self, build, running):
        self.build, self.running = build, running
        self.waiting, self.asked, self.results, self.error = {}, 0, {}, None
        self.changed = threading.Condition()
        self.round = 0

    def ask(self, crates):
        with self.changed:
            mine = self.round
            given = {}  # two checks can ask about different copies of one crate, and each needs its own answer
            for name, crate in crates.items():
                alias, n = name, 1
                while alias in self.waiting and self.waiting[alias] != crate:
                    n += 1
                    alias = f'{name}_{n}'
                self.waiting[alias], given[name] = crate, alias
            self.asked += 1
            self._go_if_ready()
            while self.round == mine:
                self.changed.wait()
            if self.error:
                raise self.error
            return {name: self.results[alias] for name, alias in given.items()}

    def leave(self):
        with self.changed:
            self.running -= 1
            self._go_if_ready()

    def _go_if_ready(self):
        if not self.waiting or self.asked < self.running:
            return
        try:
            self.results, self.error = self.build(self.waiting), None
        except Exception as error:
            self.error = error
        self.waiting, self.asked = {}, 0
        self.round += 1
        self.changed.notify_all()


def run(jobs, build):
    """What each job gives, or the exception that stopped it, in the same order. A job gets a `build` to ask."""
    rounds, found = _Rounds(build, len(jobs)), [None] * len(jobs)

    def one(i):
        try:
            found[i] = jobs[i](rounds.ask)
        except Exception as error:
            found[i] = error
        finally:
            rounds.leave()

    threads = [threading.Thread(target=one, args=(i,)) for i in range(len(jobs))]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join()
    return found
