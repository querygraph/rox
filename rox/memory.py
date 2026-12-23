"""Remember what Rattle said about a crate, so that the same files aren't proved twice.

An answer is kept under a hash of everything that could change it: the crate's files, how Rox
asks about them, and the exact Rattle.
Only a proof, or a failure at a named place in the crate, is kept. A crash or a timeout is always tried again.
"""

from dataclasses import asdict
import hashlib
import json
import os
import pathlib

from . import rattle

FOLDER = pathlib.Path(os.environ.get('XDG_CACHE_HOME') or pathlib.Path.home() / '.cache') / 'rox'
READER = pathlib.Path(rattle.__file__).read_text()  # read once, so that an edit during a run can't mislabel its answers


def version():
    """What identifies the Rattle in use. The file that has it all is named after a hash of it."""
    return rattle.PROVER['id']


def _key(package, version):
    parts = [version, READER, json.dumps(asdict(package), sort_keys=True)]
    return hashlib.sha256(json.dumps(parts).encode()).hexdigest()


def remembering(build=rattle.build, folder=FOLDER, version=version):
    """A `build` that asks Rattle only about what it hasn't seen."""
    current = version()

    def remembered(crates):
        # A crate's own name is in its invariants, and it is all that a name can change.
        places = {name: folder / f'{_key(package, current)}.json' for name, package in crates.items()}
        found = {name: _load(place) for name, place in places.items()}
        fresh = {name: package for name, package in crates.items() if found[name] is None}
        if fresh:
            for name, result in build(fresh).items():
                found[name] = result
                if result.proved or (result.problems and all(p.file and p.line for p in result.problems)):
                    _save(places[name], result)
        return found
    return remembered


def _load(place):
    try:
        data = json.loads(place.read_text())
        return rattle.Result(data['proved'], [rattle.Problem(**p | {'goals': [rattle.Goal(**g) for g in p['goals']]}) for p in data['problems']])
    except (OSError, ValueError, KeyError, TypeError):
        return None


def _save(place, result):
    place.parent.mkdir(parents=True, exist_ok=True)
    partial = place.with_suffix(f'.{os.getpid()}')
    partial.write_text(json.dumps(asdict(result)))
    partial.replace(place)
