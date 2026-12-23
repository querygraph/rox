"""Remember what Rattle said about a crate, so that the same files aren't proved twice.

An answer is kept under a hash of everything that could change it: the crate's files, the build file and
tactic that Rox adds, and the exact Rattle. If we can't tell which Rattle this is, nothing is remembered.
Only a proof, or a failure at a named place in the crate, is kept. A crash or a timeout is always tried again.
"""

from dataclasses import asdict
import hashlib
import json
import os
import pathlib
import subprocess

from . import rattle

FOLDER = pathlib.Path(os.environ.get('XDG_CACHE_HOME') or pathlib.Path.home() / '.cache') / 'rox'
READER = pathlib.Path(rattle.__file__).read_text()  # read once, so that an edit during a run can't mislabel its answers


def version():
    """What identifies the Rattle in use: its commit, each file changed since, and the compiler. Or None."""
    def git(*words):
        # Without optional locks, git writes nothing in that folder.
        return subprocess.run(['git', '--no-optional-locks', '-C', str(source), *words], capture_output=True, text=True, check=True).stdout
    try:
        source = rattle.source()
        if source is None:
            return None
        parts = [git('rev-parse', 'HEAD')]
        changed = git('status', '--porcelain', '-z', '--untracked-files=all', '--no-renames').split('\0')
        for path in [source / entry[3:] for entry in changed if entry] + [source / 'rattle/build/rattle']:
            seen = path.stat() if path.exists() else None
            parts.append(f'{path} {seen and (seen.st_size, seen.st_mtime_ns)}')
        return '\n'.join(parts)
    except (OSError, subprocess.CalledProcessError):
        return None


def _key(package, version):
    parts = [version, rattle.BUILD, rattle.TACTIC, READER, json.dumps(asdict(package), sort_keys=True)]
    return hashlib.sha256(json.dumps(parts).encode()).hexdigest()


def remembering(build=rattle.build, folder=FOLDER, version=version):
    """A `build` that asks Rattle only about what it hasn't seen."""
    current = version()
    if current is None:
        return build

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
