"""Run `rox check` on Rattle's sample programs, as ordinary Rust, and summarize what it says."""
import json, pathlib, subprocess, sys, time

root = pathlib.Path(__file__).resolve().parent.parent
samples = root.parent / 'rattle/rattle/tests/first_programs'
out = root / 'results/programs'
out.mkdir(parents=True, exist_ok=True)
copies = pathlib.Path(sys.argv[1])
copies.mkdir(parents=True, exist_ok=True)
for path in sorted(samples.glob('*/src/main.rt')):
    name = path.parent.parent.name
    copy = copies / f'{name}.rs'
    copy.write_text(path.read_text().replace('#![dialect(Rust)]\n', '\n', 1))
    start = time.time()
    done = subprocess.run([root / 'bin/rox', 'check', '--json', copy], capture_output=True, text=True)
    took = time.time() - start
    if not done.stdout:
        print(f'{name}: {done.stderr.strip()[-300:]}', flush=True)
        continue
    report = json.loads(done.stdout)
    report['file'] = f'{name}.rs'
    (out / f'{name}.json').write_text(json.dumps(report, indent=1, ensure_ascii=False) + '\n')
    found = report['functions']
    count = lambda key, value: sum(f[key] == value for f in found)
    print(f"{name}: {len(found)} functions, {count('safe', 'yes')} safe, never {count('panics', 'never')}, may {count('panics', 'may')}, "
          f"unknown {count('panics', 'unknown')}, {report['builds']} builds, {took:.0f}s {report['notes']} {report['refused'][:2]}", flush=True)
