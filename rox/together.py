"""Check many crates at once. Rounds.py says how they share their builds."""

import sys
import time

from . import rattle, rounds
from .check import check


def saying(build, start):
    """A `build` that says on standard error what each round asks for."""
    def said(crates):
        print(f'{time.time() - start:.0f}s: proving {len(crates)} copies', file=sys.stderr, flush=True)
        return build(crates)
    return said


def check_all(crates, build=rattle.build, ends=None):
    """The report of each crate, or the exception that stopped its check, in the same order. `ends` says which to ask that of."""
    return rounds.run([lambda ask, crate=crate, i=i: check(crate, ask, bool(ends and ends[i])) for i, crate in enumerate(crates)], build)
