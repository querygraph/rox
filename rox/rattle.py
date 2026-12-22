"""Run Rattle on a crate in the container, and read what it prints."""

from dataclasses import dataclass, field
import io
import re
import subprocess
import tarfile

CONTAINER = 'rox-lab'
HOME = '/src/rox'
LIMIT = 900  # seconds

BUILD = '''load("@rattle//bazel:rules.bzl", "rattle_library")

rattle_library(
    name = "{name}",
    root = "src/lib.{kind}",
    deps = ["@rattle//library/std"],
)
'''
TACTIC = '''from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where

pub from Rattle.core.specs.Lemmas.Auto use auto as default_tactic
'''


class Unavailable(Exception):
    """The checker didn't run, so nothing is known."""


@dataclass
class Goal:
    name: str
    line: int
    text: str


@dataclass
class Problem:
    """One error. Without goals, Rattle refused the code before it proved anything."""
    message: str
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


def start():
    if _docker('start', CONTAINER).returncode:
        raise Unavailable(f'The container {CONTAINER} isn\'t there. Start Docker, then run tools/lab.sh start.')


def build(crates):
    """Prove several crates in one build. `crates` maps a name to its root's kind and text."""
    packed = io.BytesIO()
    with tarfile.open(fileobj=packed, mode='w') as archive:
        for name, (kind, text) in crates.items():
            for path, content in [('BUILD.bazel', BUILD.format(name=name, kind=kind)),
                                  ('proofs/Lib.antt', TACTIC), (f'src/lib.{kind}', text)]:
                data = content.encode()
                entry = tarfile.TarInfo(f'{name}/{path}')
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
    names = ' '.join(crates)
    unpacked = _docker('exec', '-i', CONTAINER, 'sh', '-c',
                       f'mkdir -p {HOME}/gen && cd {HOME}/gen && rm -rf {names} && tar xf - --no-same-owner', input=packed.getvalue())
    if unpacked.returncode:
        raise Unavailable(unpacked.stdout.decode(errors='replace').strip())
    done = _docker('exec', '-w', HOME, CONTAINER, 'timeout', str(LIMIT), 'bazel', '--max_idle_secs=86400', 'build', '--curses=no',
                   '--color=no', '--noshow_progress', '--keep_going', '--show_result=20', *[f'//gen/{name}' for name in crates])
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
        elif current and (match := re.match(r' *--> gen/(\w+)/src/lib\.\w+:(\d+):(\d+)', line)):
            if not mine and match[1] == name:
                mine, current.line, current.column = True, int(match[2]), int(match[3])
                found.append(current)
        elif mine and (match := re.match(r' +goal (\S+?)(?:, line (\d+))? : (.*)', line)):
            current.goals.append(Goal(match[1], int(match[2] or current.line), match[3]))
    return found
