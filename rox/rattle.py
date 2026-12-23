"""Run Rattle on a crate in the container, and read what it prints."""

from dataclasses import dataclass, field
import io
import json
import pathlib
import re
import subprocess
import tarfile
import uuid

CONTAINER = 'rox-lab'
HOME = '/src/rox'
LIMIT = 900  # seconds
JOBS = 8  # other containers share these cores

BUILD = '''load("@rattle//bazel:rules.bzl", "rattle_library")

package(default_visibility = ["//visibility:public"])

rattle_library(
    name = "{name}",{extra}
    crate_edition = "{edition}",
    crate_features = {features},
    root = "src/{root}",
    deps = {deps},
)
'''
BY_HAND = 'a proof by hand'
TACTIC = '''from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where

pub from Rattle.core.specs.Lemmas.Auto use auto as default_tactic
'''


class Unavailable(Exception):
    """The checker didn't run, so nothing is known."""


@dataclass
class Package:
    root: str
    files: dict  # each path below `src/`, and its text
    edition: str = '2024'
    features: tuple = ()
    invariants: str = ''  # with THIS_CRATE for its name
    const_eval: bool = False  # whether its constants run another crate's functions
    uses: dict = field(default_factory=dict)  # the Package of each crate that it uses, by name


@dataclass
class Goal:
    name: str
    line: int
    text: str


@dataclass
class Problem:
    """One error. Without goals, Rattle refused the code before it proved anything."""
    message: str
    file: str = ''  # a path in the crate's folder
    line: int = 0
    column: int = 0
    goals: list = field(default_factory=list)


@dataclass
class Result:
    proved: bool
    problems: list


def _docker(*words, **options):
    try:
        return subprocess.run(['docker', *words], stdout=subprocess.PIPE, stderr=subprocess.STDOUT, **options)
    except FileNotFoundError:
        raise Unavailable('Docker isn\'t installed.') from None


def source():
    """The folder on this machine that the container has as its Rattle, or None."""
    asked = _docker('inspect', CONTAINER, '--format', '{{range .Mounts}}{{if eq .Destination "/src/rattle"}}{{.Source}}{{end}}{{end}}')
    folder = asked.stdout.decode(errors='replace').strip()
    return pathlib.Path(folder) if asked.returncode == 0 and folder else None


def _stoppable(*words):
    """Run something in the container, and stop it there too if we are stopped. Otherwise it would hold Bazel's lock."""
    pid = f'/tmp/rox-{uuid.uuid4().hex}'
    try:
        return _docker('exec', '-w', HOME, CONTAINER, 'sh', '-c', f'echo $$ > {pid}; exec "$@"', 'sh', *words)
    except BaseException:
        _docker('exec', CONTAINER, 'sh', '-c', f'kill -INT $(cat {pid})')
        raise
    finally:
        _docker('exec', CONTAINER, 'rm', '-f', pid)


def start():
    if _docker('start', CONTAINER).returncode:
        raise Unavailable(f'The container {CONTAINER} isn\'t there. Start Docker, then run tools/lab.sh start.')


def _places(crates):
    """Each crate and each one that it uses, with its folder, its name and the crate that it is for."""
    found = {}

    def add(crate, top):
        for name, each in crate.uses.items():
            if (place := f'{top}/deps/{name}') not in found:
                found[place] = place, name, each, top
                add(each, top)
    for name, crate in crates.items():
        found[name] = name, name, crate, name
        add(crate, name)
    return list(found.values())


def build(crates):
    """Prove several crates in one build. `crates` maps a name to its Package."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode='w') as archive:
        for place, name, crate, top in _places(crates):
            features = '[' + ', '.join(f'"{f}"' for f in crate.features) + ']'
            files = {f'src/{path}': text for path, text in crate.files.items()}
            files['BUILD.bazel'] = BUILD.format(name=name, root=crate.root, edition=crate.edition, features=features,
                                                deps=json.dumps(['@rattle//library/std', *(f'//gen/{top}/deps/{each}' for each in sorted(crate.uses))]),
                                                extra='\n    const_eval = True,' if crate.const_eval else '')
            files['proofs/Lib.antt'] = TACTIC
            if crate.invariants:
                files['proofs/Invariants.antt'] = crate.invariants.replace('THIS_CRATE', name)
            for path, content in files.items():
                data = content.encode()
                entry = tarfile.TarInfo(f'{place}/{path}')
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
    names = ' '.join(crates)
    unpacked = _docker('exec', '-i', CONTAINER, 'sh', '-c',
                       f'mkdir -p {HOME}/gen && cd {HOME}/gen && rm -rf {names} && tar xf - --no-same-owner', input=packed.getvalue())
    if unpacked.returncode:
        raise Unavailable(unpacked.stdout.decode(errors='replace').strip())
    done = _stoppable('timeout', str(LIMIT), 'bazel', '--max_idle_secs=86400', 'build', '--curses=no',
                   '--color=no', '--noshow_progress', '--keep_going', f'--jobs={JOBS}', f'--show_result={len(crates)}', *[f'//gen/{name}' for name in crates])
    log = done.stdout.decode(errors='replace')
    if done.returncode == 124:
        raise Unavailable(f'Rattle didn\'t finish in {LIMIT} seconds.')
    results = {name: Result(done.returncode == 0, problems(log, name)) for name in crates}
    if done.returncode:
        for name, result in results.items():
            # Bazel names each target that it couldn't build. Trust only that, and not a quiet log.
            result.proved = not result.problems and f'//gen/{name}:{name} up-to-date' in log
        if not any(result.problems for result in results.values()):
            raise Unavailable('Rattle failed without naming a place in the file.\n' + log[-1500:])
    return results


def problems(log, name):
    """The errors in a build's log that point into the crate `name`."""
    found, current, mine = [], None, False
    for line in log.splitlines():
        if match := re.match(r'error(?:\[\w+\])?: (.*)', line):
            current, mine = Problem(match[1]), False
        elif current and (match := re.match(r' *--> gen/(\w+)/(\S+?):(\d+):(\d+)', line)):
            if not mine and match[1] == name:
                mine, current.file, current.line, current.column = True, match[2], int(match[3]), int(match[4])
                found.append(current)
        elif mine and (match := re.match(r' +goal (\S+?)(?:, line (\d+))? : (.*)', line)):
            current.goals.append(Goal(match[1], int(match[2] or current.line), match[3]))
        elif mine and (match := re.match(r' +by hand (\S+) : ', line)):
            current.goals.append(Goal(match[1], current.line, BY_HAND))
    # Each of Rattle's steps repeats an error that stops it.
    return [problem for i, problem in enumerate(found) if problem not in found[:i]]
