"""Run `rox check` on many crates at once, and summarize what it says.

    tools/trial.py COPIES          Rattle's sample programs, copied to the folder COPIES as ordinary Rust
    tools/trial.py --crates PATH.. some crates or files as they are
"""
import json, pathlib, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(root))
from rox import crate, memory, rattle
from rox.together import check_all, saying

if sys.argv[1] == '--crates':
    paths, out = [pathlib.Path(p) for p in sys.argv[2:]], root / 'results/crates'
else:
    samples = root.parent / 'rattle/rattle/tests/first_programs'
    copies, paths, out = pathlib.Path(sys.argv[1]), [], root / 'results/programs'
    copies.mkdir(parents=True, exist_ok=True)
    for path in sorted(samples.glob('*/src/main.rt')):
        paths.append(copies / f'{path.parent.parent.name}.rs')
        paths[-1].write_text(path.read_text().replace('#![dialect(Rust)]\n', '\n', 1))
out.mkdir(parents=True, exist_ok=True)

start = time.time()
rattle.start()
found, names = [], []
for path in paths:
    try:
        found.append(crate.find(path))
        names.append(path.stem if path.suffix == '.rs' else path.name)
    except (OSError, ValueError) as error:
        print(f'{path.name}: {error}')
totals = {}
for name, report in zip(names, check_all(found, saying(memory.remembering(), start))):
    if isinstance(report, Exception):
        print(f'{name}: {type(report).__name__}: {str(report)[-300:]}')
        continue
    data = report.data() | {'folder': name}
    (out / f'{name}.json').write_text(json.dumps(data, indent=1, ensure_ascii=False) + '\n')
    functions = data['functions']
    count = lambda key, value: sum(f[key] == value for f in functions)
    counts = {'functions': len(functions), 'safe': count('safe', 'yes'), 'safe if': count('safe', 'yes, if'), 'never': count('panics', 'never'), 'may': count('panics', 'may'),
              'unknown': count('panics', 'unknown'), 'builds': data['builds']}
    totals = {key: totals.get(key, 0) + n for key, n in counts.items()}
    print(f'{name}: ' + ', '.join(f'{n} {key}' for key, n in counts.items()), data['notes'],
          [f"{p['file']}:{p['line']} {p['message']}" for p in data['refused'][:3]])
print('all: ' + ', '.join(f'{n} {key}' for key, n in totals.items()) + f'. {time.time() - start:.0f} seconds.')
