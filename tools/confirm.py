"""Check every file in tests/files with real Rattle, and compare each verdict with the one in tests/expected.json.

    tools/confirm.py            exit status 1 if anything differs
    tools/confirm.py --accept   save what Rattle says now, and print what that changes, to be read before a commit
    tools/confirm.py --fresh    prove everything again, even what Rox remembers
"""
import difflib, json, pathlib, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(root))
from rox import crate, memory, rattle
from rox.together import check_all, saying

folder, saved = root / 'tests/files', root / 'tests/expected.json'
paths = sorted(p for p in folder.rglob('*') if p.name == 'Cargo.toml' or p.suffix == '.rs'
               and not any((parent / 'Cargo.toml').exists() for parent in p.parents if parent.is_relative_to(folder)))
start = time.time()
rattle.start()
build = rattle.build if '--fresh' in sys.argv else memory.remembering()
found = {}
for path, report in zip(paths, check_all([crate.find(p) for p in paths], saying(build, start), [p.stem == 'ends' for p in paths])):
    if isinstance(report, Exception):
        raise report
    lines = [f'{v.file} {v.name}: safe {v.safe}, panics {v.panics}' + ('' if v.ends == 'not asked' else f', ends {v.ends}') + ''.join(f'\n  rule {r.line} {r.proved}: {r.text}' for r in v.rules)
             + ''.join(f'\n  line {r.line}: {r.message}' for r in v.reasons) for v in report.functions]
    lines += [f"set aside: {each['file']} {each['id']}" for each in report.aside]
    lines += [f'stopped at {p.file} {p.line}: {p.message}' for p in report.refused] + report.notes
    found[path.relative_to(folder).as_posix()] = '\n'.join(lines).split('\n')
flat = lambda reports: [f'{name}: {line}' for name, lines in reports.items() for line in lines]
changes = list(difflib.unified_diff(flat(json.loads(saved.read_text()) if saved.exists() else {}), flat(found), 'expected', 'found', lineterm='', n=0))
if '--accept' in sys.argv:
    saved.write_text(json.dumps(found, indent=1, ensure_ascii=False) + '\n')
print('\n'.join(changes) or f'All {len(paths)} files are as expected.')
print(f'{time.time() - start:.0f} seconds.')
sys.exit(bool(changes) and '--accept' not in sys.argv)
