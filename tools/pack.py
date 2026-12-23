"""Pack what Rattle needs to prove a crate, and nothing else, into one file that Docker can import.

    tools/pack.py    needs the container of tools/lab.sh, with Rattle built in it

It writes _build/rox-rattle-ID.tar.xz, and rox/prover.json, which says which file this Rox belongs to. The file has
the compiler, which is one static program, the compiled standard library, the checked logic with its sources,
the licenses, and Alpine's shell. Its ID is a hash of all of that, so the same files give the same ID.
"""
import hashlib, io, json, lzma, pathlib, re, subprocess, sys, tarfile

root = pathlib.Path(__file__).resolve().parent.parent
LAB, SAMPLE = 'rox-lab', 'packed'
STEPS = ('RattleInterface', 'RattleContracts', 'RattleTheorem', 'RattleTyping')
BUILD = f'''load("@rattle//bazel:rules.bzl", "rattle_library")
rattle_library(name = "{SAMPLE}", const_eval = True, root = "src/lib.rs", srcs = ["src/lib.rs"], proofs = [], deps = ["@rattle//library/std"])
'''


def lab(command, **options):
    return subprocess.run(['docker', 'exec', '-i', '-w', '/src/rox', LAB, 'sh', '-c', command], check=True, stdout=subprocess.PIPE, **options).stdout


lab(f'mkdir -p gen/{SAMPLE}/src && cat > gen/{SAMPLE}/BUILD.bazel && echo "pub fn a() {{}}" > gen/{SAMPLE}/src/lib.rs', input=BUILD.encode())
lab(f'bazel --max_idle_secs=86400 build --jobs=8 --curses=no --noshow_progress //gen/{SAMPLE}')
data = json.loads(lab(f'bazel aquery //gen/{SAMPLE} --output=jsonproto 2>/dev/null'))
fragments, sets = {f['id']: f for f in data['pathFragments']}, {s['id']: s for s in data['depSetOfFiles']}


def path(id):
    fragment = fragments[id]
    return (path(fragment['parentId']) + '/' if 'parentId' in fragment else '') + fragment['label']


def members(id):
    return set(sets[id].get('directArtifactIds', [])).union(*map(members, sets[id].get('transitiveDepSetIds', [])))


artifacts = {a['id']: path(a['pathFragmentId']) for a in data['artifacts']}
actions = {a['mnemonic']: a for a in data['actions'] if a['mnemonic'] in STEPS}
assert set(actions) == set(STEPS), 'Rattle proves a crate in other steps now, so read bazel/proofs.bzl again.'
inputs = sorted({artifacts[i] for a in actions.values() for s in a['inputDepSetIds'] for i in members(s)} - {f'gen/{SAMPLE}/src/lib.rs'})
inputs = [name for name in inputs if f'gen/{SAMPLE}/' not in name]
# The words of each step that are the same for every crate. rox/rattle.py adds a crate's own.
words = {step.removeprefix('Rattle').lower(): [w for w in action['arguments']] for step, action in actions.items()}
known = {'program': words['typing'][0], 'environment': {e['key']: e['value'] for e in actions['RattleTyping']['environmentVariables']}, 'steps': words, 'sample': SAMPLE}

commit = subprocess.run(['git', '--no-optional-locks', '-C', root.parent / 'rattle', 'rev-parse', 'HEAD'], check=True, capture_output=True, text=True).stdout.strip()
files = lab('cd "$(bazel info execution_root 2>/dev/null)" && tar -chf - --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner -T -', input='\n'.join(inputs).encode())
notices = lab('cd /src/rattle && tar -chf - --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner LICENSE NOTICE rattle/NOTICE antt/NOTICE.md')
alpine = subprocess.run(['docker', 'create', '--platform', 'linux/amd64', 'alpine:latest'], check=True, capture_output=True, text=True).stdout.strip()
base = subprocess.run(['docker', 'export', alpine], check=True, stdout=subprocess.PIPE).stdout
subprocess.run(['docker', 'rm', alpine], check=True, stdout=subprocess.DEVNULL)

digest = hashlib.sha256()
packed = io.BytesIO()
with tarfile.open(fileobj=packed, mode='w') as out:
    for prefix, archive in (('', base), ('rattle/', files), ('licenses/', notices)):
        with tarfile.open(fileobj=io.BytesIO(archive)) as source:
            for entry in source:
                if not prefix and re.match(r'(dev|proc|sys|etc/(hosts|hostname|resolv\.conf|mtab)|\.dockerenv)', entry.name):
                    continue
                content = source.extractfile(entry).read() if entry.isreg() else b''
                entry.name, entry.mtime = prefix + entry.name, 0
                if entry.islnk():
                    entry.linkname = prefix + entry.linkname
                digest.update(f'{entry.name} {entry.mode} {entry.linkname} '.encode() + hashlib.sha256(content).digest())
                out.addfile(entry, io.BytesIO(content) if entry.isreg() else None)
id = digest.hexdigest()[:16]
place = root / f'_build/rox-rattle-{id}.tar.xz'
place.parent.mkdir(exist_ok=True)
subprocess.run(['xz', '-T0', '-6', '-c'], input=packed.getvalue(), stdout=place.open('wb'), check=True)
described = {'id': id, 'file': place.name, 'sha256': hashlib.sha256(place.read_bytes()).hexdigest(), 'bytes': place.stat().st_size, 'rattle': commit} | known
(root / 'rox/prover.json').write_text(json.dumps(described, indent=1) + '\n')
print(f'{place} has {len(inputs)} of Rattle\'s files, and is {place.stat().st_size >> 20} MB.')
