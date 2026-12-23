"""Prove crates with Rattle, and read what it prints.

Rattle, its standard library and its logic come as one file that tools/pack.py makes. Docker runs it, without a
network. We ask for the same four steps as Rattle's own build rules, in bazel/proofs.bzl, for each crate and each
crate that it uses. A crate is proved when its theorem and the types of it are. Its folder is named after a hash
of all that goes into it, so a crate that is proved once is there for all that use it.
"""

from dataclasses import asdict, dataclass, field
import hashlib
import io
import json
import lzma
import os
import pathlib
import re
import shlex
import shutil
import subprocess
import tarfile
import uuid

PROVER = json.loads((pathlib.Path(__file__).parent / 'prover.json').read_text())
IMAGE = f'rox-rattle:{PROVER["id"]}'
CONTAINER = f'rox-rattle-{PROVER["id"]}'
LIMIT = 900  # seconds
KEPT = 100  # crates whose proofs stay in the container
BY_HAND = 'a proof by hand'
TACTIC = '''from RattleGenerated.Prelude use ThisTarget
mod proofs ⦃this_target : ThisTarget⦄ where

pub from Rattle.core.specs.Lemmas.Auto use auto as default_tactic
'''


# One crate. It is proved only if each step says so and all that it uses is proved.
ONE = '''cd /rattle/work/$1 && touch . && [ ! -e proved ] || exit 0
for each in $(cat needs); do [ -e ../$each/proved ] || { echo "error: a crate that this one uses is not proved" > log; exit 0; }; done
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs -exec rm -rf {} +
result=failed
sh -e steps > log 2>&1 && result=proved
# Another crate reads only these. The rest is several megabytes.
find . -mindepth 1 -maxdepth 1 ! -name src ! -name proofs ! -name steps ! -name needs ! -name log ! -name '*.rti' ! -name '*.rtc' ! -name '*.contracts' ! -name '*.contracts.*' -exec rm -rf {} +
rm -rf *.cache
touch $result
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
    called: str = ''  # its name, if that isn't the one that it is asked for by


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


def _exists(kind, name):
    return not _docker(kind, 'inspect', name).returncode


def _file():
    """Where the prover's file is, or None. ROX_RATTLE can say."""
    given = os.environ.get('ROX_RATTLE')
    here = pathlib.Path(__file__).resolve().parent.parent
    places = [pathlib.Path(given)] if given else [folder / PROVER['file'] for folder in (here, here / '_build', pathlib.Path.home() / '.cache/rox')]
    return next((place for place in places if place.exists()), None)


def start():
    """Have the prover's container up. The first time, this takes a minute to unpack its file."""
    asked = _docker('container', 'inspect', '--format', '{{.State.Running}}', CONTAINER)
    if asked.returncode:
        if not _exists('image', IMAGE):
            _import()
        made = _docker('run', '-d', '--init', '--platform', 'linux/amd64', '--network', 'none', '--name', CONTAINER, IMAGE, 'sleep', '2147483647')
        if made.returncode and not _exists('container', CONTAINER):
            raise Unavailable('Docker can\'t start the prover. ' + made.stdout.decode(errors='replace').strip())
    elif asked.stdout.strip() != b'true' and (started := _docker('start', CONTAINER)).returncode:
        raise Unavailable('Docker can\'t start the prover. ' + started.stdout.decode(errors='replace').strip())


def _import():
    if (info := _docker('info', '--format', '{{.ServerVersion}}')).returncode:
        raise Unavailable('Docker isn\'t running. ' + info.stdout.decode(errors='replace').strip())
    place = _file()
    if not place:
        raise Unavailable(f'Rox needs {PROVER["file"]}, which has Rattle in it. Put it in ~/.cache/rox, or set ROX_RATTLE to its path.')
    digest = hashlib.sha256()
    with place.open('rb') as file:
        while part := file.read(1 << 20):
            digest.update(part)
        if digest.hexdigest() != PROVER['sha256']:
            raise Unavailable(f'{place} isn\'t the file that this Rox was made with, or it is damaged.')
        # Docker may have no xz, so we unpack it.
        file.seek(0)
        with subprocess.Popen(['docker', 'import', '--platform', 'linux/amd64', '--change', 'ENV PATH=/usr/sbin:/usr/bin:/sbin:/bin', '-', IMAGE],
                              stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.STDOUT) as importing:
            try:
                shutil.copyfileobj(lzma.open(file), importing.stdin, 1 << 20)
                importing.stdin.close()
            except BrokenPipeError:
                pass
            said = importing.stdout.read().decode(errors='replace').strip()
    if importing.returncode:
        raise Unavailable('Docker can\'t unpack the prover. ' + said)


def _jobs():
    """How many crates to prove at once. Each can take 5 GB and two processors, and others may be at work here too."""
    asked = _docker('info', '--format', '{{.NCPU}} {{.MemTotal}}').stdout.split()
    return max(1, min(8, int(asked[0]) // 2, int(asked[1]) // 5_000_000_000)) if len(asked) == 2 and all(map(bytes.isdigit, asked)) else 1


class _Place:
    """A crate, and where it is proved."""
    def __init__(self, name, package, made):
        self.name, self.package = package.called or name, package
        self.uses = {each: _place(each, used, made) for each, used in sorted(package.uses.items())}
        self.depth = 1 + max((each.depth for each in self.uses.values()), default=-1)
        about = [PROVER['id'], TACTIC, ONE, self.name, asdict(package) | {'uses': {each: used.hash for each, used in self.uses.items()}}, self.steps()]
        self.hash = hashlib.sha256(json.dumps(about, sort_keys=True).encode()).hexdigest()[:24]

    def below(self):
        """The crates that this one uses, itself or through others, each after those that it uses."""
        found = {}
        for each in self.uses.values():
            found |= {other.name: other for other in each.below()} | {each.name: each}
        return list(found.values())

    def steps(self):
        """The commands that prove it."""
        return ''.join(' '.join(f'{key}={shlex.quote(value)}' for key, value in PROVER['environment'].items()) + ' ' + shlex.join(self._words(step)) + '\n'
                       for step in ('interface', 'contracts', 'theorem', 'typing'))

    def _words(self, step):
        """The words that tools/pack.py saw for a sample crate that uses only `std`, with this crate in its place."""
        package, sample, given = self.package, PROVER['sample'], PROVER['steps'][step]
        built, for_constants = f'bazel-out/k8-fastbuild/bin/gen/{sample}/{sample}.', step == 'interface' or package.const_eval
        words, i = [], 0
        while i < len(given):
            option, value = given[i], given[i + 1] if i + 1 < len(given) else ''
            if option in ('--untracked', f'gen/{sample}/src/lib.rs') or option.startswith(built):
                break  # what the step is about, which comes last
            if option == '--crate-name':
                words += [option, self.name]
            elif option in ('--output', '--codegen-output'):
                words += [option, value.replace(built, self.at() + '.')]
            elif not option.startswith('--'):
                words.append(option)
                i -= 1
            elif not value.startswith(built) and (option != '--codegen-interface' or for_constants):
                words += [option, value]
            i += 2
        words += [w for feature in package.features for w in ('--feature', f'{self.name}/{feature}')]
        words += ['--edition', f'{self.name}/{package.edition}']
        if step == 'typing':
            words += [w for each in self.below() for w in ('--contracts', f'{each.at()}.contracts')] + [f'{self.at()}.theorem']
        else:
            for option, ending in (('--interface', 'rti'), ('--codegen-interface', 'rtc'), ('--contracts', 'contracts')):
                if option == '--interface' or option == '--codegen-interface' and for_constants or option == '--contracts' and step != 'interface':
                    words += [w for each in self.uses.values() for w in (option, f'{each.at()}.{ending}')]
            if step == 'theorem':
                words += ['--contracts', f'{self.at()}.contracts']
                words += [w for name in ['Invariants.antt'] * bool(package.invariants) + ['Lib.antt'] for w in ('--antt', f'{name}={self.at("proofs")}/{name}')]
            words += ['--untracked'] * ('--untracked' in given) + [f'{self.at("src")}/{package.root}']
        if any(sample in word for word in words if self.name not in word):
            raise Unavailable('prover.json has a word that Rox doesn\'t know.')
        return words

    def at(self, inside=''):
        """Its place in the container. While its hash is being made, a fixed word stands for it."""
        return f'work/{getattr(self, "hash", "THIS")}/{inside or self.name}'

    def files(self):
        package = self.package
        found = {f'src/{path}': text for path, text in package.files.items()} | {'proofs/Lib.antt': TACTIC}
        if package.invariants:
            found['proofs/Invariants.antt'] = package.invariants.replace('THIS_CRATE', self.name)
        return found | {'steps': 'cd /rattle\n' + self.steps(), 'needs': '\n'.join(each.hash for each in self.uses.values())}


def _place(name, package, made):
    """One _Place for each package, however many crates use it."""
    place = _Place(name, package, made)
    return made.setdefault(place.hash, place)


def build(crates):
    """Prove several crates at once. `crates` maps a name to its Package."""
    made = {}
    tops = {name: _place(name, crate, made) for name, crate in crates.items()}
    packed, mark = io.BytesIO(), uuid.uuid4().hex
    with tarfile.open(fileobj=packed, mode='w') as archive:
        def add(path, content):
            data = content.encode()
            entry = tarfile.TarInfo(path)
            entry.size = len(data)
            archive.addfile(entry, io.BytesIO(data))
        for place in made.values():
            for path, content in place.files().items():
                add(f'{place.hash}/{path}', content)
        lines, jobs = [f'mark={mark}', 'cd /rattle/new/$mark && mkdir -p /rattle/work',
                       'for each in */; do [ -e /rattle/work/$each ] || mv $each /rattle/work/; done', 'cp one /rattle/one', 'cd /rattle/work'], _jobs()
        for depth in range(max(place.depth for place in made.values()) + 1):
            level = [place.hash for place in made.values() if place.depth == depth]
            lines.append(f'echo {" ".join(level)} | xargs -n1 -P{jobs} sh /rattle/one')
        for name, place in tops.items():
            lines.append(f'echo; echo "$mark {name} $([ -e {place.hash}/proved ] && echo proved || echo failed)"; cat {place.hash}/log')
        lines.append(f'echo; echo "$mark"; ls -1td */ | tail -n +{KEPT} | xargs rm -rf; rm -rf /rattle/new/$mark; find /rattle/new -mindepth 1 -maxdepth 1 -mmin +60 -exec rm -rf {{}} +')
        add('run', '\n'.join(lines) + '\n')
        add('one', ONE)
    unpacked = _docker('exec', '-i', CONTAINER, 'sh', '-c', f'mkdir -p /rattle/new/{mark} && tar -C /rattle/new/{mark} -xf -', input=packed.getvalue())
    if unpacked.returncode:
        raise Unavailable(unpacked.stdout.decode(errors='replace').strip())
    done = _stoppable('timeout', str(LIMIT), 'flock', '/rattle/lock', 'sh', f'/rattle/new/{mark}/run')
    log = done.stdout.decode(errors='replace')
    parts = re.split(rf'^{mark}(?: (\w+) (proved|failed))?$', log, flags=re.M)
    if done.returncode or len(parts) != 3 * len(tops) + 4:
        raise Unavailable(f'Rattle didn\'t finish in {LIMIT} seconds.' if done.returncode in (124, 143) else 'The prover stopped.\n' + log[-1500:])
    results = {}
    for name, verdict, said in zip(parts[1::3], parts[2::3], parts[3::3]):
        if name:
            results[name] = Result(verdict == 'proved', [] if verdict == 'proved' else problems(said, tops[name].hash))
            if verdict == 'failed' and not results[name].problems:
                raise Unavailable('Rattle failed without naming a place in the file.\n' + said[-1500:])
    return results


def _stoppable(*words):
    """Run something in the container, and stop all of it there too if we are stopped. Otherwise it would hold the lock."""
    pid = f'/tmp/rox-{uuid.uuid4().hex}'
    try:
        return _docker('exec', CONTAINER, 'sh', '-c', f'echo $$ > {pid}; exec "$@"', 'sh', *words)
    except BaseException:
        _docker('exec', CONTAINER, 'sh', '-c', f'kill -TERM -$(cat {pid})')
        raise
    finally:
        _docker('exec', CONTAINER, 'rm', '-f', pid)


def problems(log, name):
    """The errors in a build's log that point into the folder `name` of the prover's work."""
    found, current, mine = [], None, False
    for line in log.splitlines():
        if match := re.match(r'error(?:\[\w+\])?: (.*)', line):
            current, mine = Problem(match[1]), False
        elif current and (match := re.match(r' *--> work/(\w+)/(\S+?):(\d+):(\d+)', line)):
            if not mine and match[1] == name:
                mine, current.file, current.line, current.column = True, match[2], int(match[3]), int(match[4])
                found.append(current)
        elif mine and (match := re.match(r' +goal (\S+?)(?:, line (\d+))? : (.*)', line)):
            current.goals.append(Goal(match[1], int(match[2] or current.line), match[3]))
        elif mine and (match := re.match(r' +by hand (\S+) : ', line)):
            current.goals.append(Goal(match[1], current.line, BY_HAND))
    # A step can say the same thing twice.
    return [problem for i, problem in enumerate(found) if problem not in found[:i]]
