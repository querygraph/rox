"""Confirm the counts, plant bugs that must be caught, and time rechecks.

Runs in the container: tools/lab.sh run python3 tools/experiment.py [confirm|time]
"""
import pathlib, re, shutil, statistics, subprocess, sys, time

ROOT = pathlib.Path('/src/rox')
SOURCE = (ROOT / 'safe/src/functions.rs').read_text()
TACTIC = (ROOT / 'nopanic/proofs/Lib.antt').read_text()
OPEN = {'never_panics': ['average', 'midpoint', 'find_sorted', 'word_counts', 'deposit']}
OPEN['total'] = OPEN['never_panics'] + ['reverse', 'gcd']

def without(text, names):
    for name in names:
        text, n = re.subn(r'(?ms)^pub fn %s\(.*?^}\n\n?' % name, '', text)
        assert n == 1, name
    return text

def crate(name, mark, text):
    """The untouched .rs file, below a root that carries the crate's mark."""
    home = ROOT / 'gen' / name
    shutil.rmtree(home, ignore_errors=True)
    (home / 'src').mkdir(parents=True)
    (home / 'proofs').mkdir()
    (home / 'proofs/Lib.antt').write_text(TACTIC)
    (home / 'src/functions.rs').write_text(text)
    mark = f'#![{mark}]\n' if mark else ''
    (home / 'src/lib.rt').write_text('#![targets("x86_64-linux")]\n#![dialect(Rust)]\n' + mark + '\nmod functions;\npub use functions::*;\n')
    (home / 'BUILD.bazel').write_text((ROOT / 'nopanic/BUILD.bazel').read_text().replace('nopanic', name))

def bazel(*words):
    start = time.time()
    done = subprocess.run(['bazel', *words], cwd=ROOT, text=True, stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
    return done.returncode, time.time() - start, done.stdout

def failures(out):
    return sorted(set(re.findall(r'error: `functions-(\w+)`', out)))

def edited(old, new):
    assert SOURCE.count(old) == 1, old
    return SOURCE.replace(old, new)

def confirm():
    unguarded = edited('    if bytes.is_empty() {\n        return None;\n    }\n    // SAFETY', '    // SAFETY')
    cases = [
        ('only_never', 'never_panics', without(SOURCE, OPEN['never_panics']), []),
        ('only_total', 'total', without(SOURCE, OPEN['total']), []),
        ('bug_unsafe', '', unguarded, ['first_byte']),
        ('bug_swap', 'never_panics', without(edited('items.swap(0, last)', 'items.swap(0, last + 1)'), OPEN['never_panics']), ['swap_ends']),
        ('bug_reverse', 'never_panics', without(edited('bytes.len() - 1 - i;', 'bytes.len() - i;'), OPEN['never_panics']), ['reverse']),
        ('bug_withdraw', 'never_panics', without(edited('if amount > account.balance', 'if amount > account.balance + 1'), OPEN['never_panics']), ['withdraw']),
    ]
    good = True
    for name, mark, text, want in cases:
        crate(name, mark, text)
        code, took, out = bazel('build', '--curses=no', '--noshow_progress', f'//gen/{name}')
        got = failures(out)
        right = got == want and (code == 0) == (not want)
        good &= right
        print('ok  ' if right else 'BAD ', name, 'functions', len(re.findall(r'(?m)^ *pub fn ', text)), 'exit', code, 'open', got, f'{took:.1f}s', flush=True)
        if not right: print(out[-1500:])
    return good

def rechecks():
    """Edit one function's body, then recheck: the whole file, that function, and a full build."""
    crate('timed', 'never_panics', without(SOURCE, OPEN['never_panics']))
    bazel('run', '//gen/timed:timed.dev')
    path = ROOT / 'gen/timed/src/functions.rs'
    base = path.read_text()
    for label, words in [('recheck the file', ['run', '//gen/timed:timed.dev']),
                         ('recheck one function', ['run', '//gen/timed:timed.dev', '--', '--only', 'functions-swap_ends']),
                         ('full build', ['build', '//gen/timed'])]:
        took = []
        for i in range(3):
            path.write_text(base.replace('items.len() >= 2', f'items.len() >= {time.time_ns() % 100000 + 2}'))
            code, seconds, out = bazel(*words)
            if code: print(out[-900:]); break
            took.append(seconds)
        if took: print(f'{label}: median {statistics.median(took):.1f}s of', [round(t, 1) for t in took], flush=True)
    return True

sys.exit(0 if {'confirm': confirm, 'time': rechecks}[sys.argv[1]]() else 1)
