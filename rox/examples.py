"""Find an input that makes a function panic, by running it.

Rattle can say that a function may panic. An input shows that it does. We try small and extreme values on the
functions that may panic, in a private copy that the machine's own rustc builds. Finding nothing proves nothing.

This runs the author's code. So we leave out a crate that names files, the network, processes or foreign code,
or that has functions Rattle couldn't confirm. Where macOS offers a sandbox, the run can't write or connect either.
"""

from concurrent.futures import ThreadPoolExecutor
import itertools
import json
import pathlib
import re
import shutil
import subprocess
import tempfile
import threading
import uuid

from .rules import SIGNED, UNSIGNED, signature, structs
from .source import closing, tokens

CASES = 80  # for each function
SECONDS = 3  # for each function
MEMORY = 256  # megabytes
OUTSIDE = {'fs', 'net', 'process', 'env', 'os', 'thread'}
SANDBOX = '(version 1)(allow default)(deny network*)(deny file-write*)(allow file-write* (literal "/dev/null"))'


def outside(files):
    """What a crate names that could reach beyond the program, or None."""
    for text in files.values():
        items = [t.text for t in tokens(text)]
        importing = False
        for i, word in enumerate(items):
            word = word.removeprefix('r#')
            importing = word == 'use' or importing and word != ';'
            around = items[max(0, i - 1):i] + items[i + 1:i + 2]
            if word in OUTSIDE and (importing or '::' in around) or word == 'include' and '!' in around or word == 'extern' and items[i + 1:i + 2] != ['crate'] or word in ('asm', 'global_asm'):
                return word
    return None


def _open_structs(files):
    """The fields of each struct that anyone could build, since all of them are public."""
    found = structs(files)
    for text in files.values():
        items = tokens(text)
        for i, token in enumerate(items):
            if token.text == 'struct' and items[i + 1].text in found:
                at = next((j for j in range(i, len(items)) if items[j].text in '{;('), i)
                public = sum(t.text == 'pub' for t in items[at:closing(items, at)])
                if items[at].text != '{' or items[i + 2].text == '<' or public != len(found[items[i + 1].text]):
                    del found[items[i + 1].text]
    return found


def values(type, fields, depth=0):
    """Expressions of a type, the simplest first. None if we can't make one."""
    type = type.replace('&mut ', '&mut~').replace(' ', '')
    if type in UNSIGNED:
        return ['0', '1', '2', '7', f'{type}::MAX', f'{type}::MAX - 1']
    if type in SIGNED:
        return ['0', '1', '-1', '2', f'{type}::MAX', f'{type}::MIN']
    if type in ('f32', 'f64'):
        return ['0.0', '1.0', '-1.0', f'{type}::MAX', f'{type}::NAN']
    if type in ('bool', 'char', '&str', 'String', '()'):
        return {'bool': ['false', 'true'], 'char': ["'a'", "'0'", "'é'"], '()': ['()'], '&str': ['""', '"a"', '"é"', '"0"', '"a b"'],
                'String': ['String::new()', 'String::from("a")', 'String::from("é")']}[type]
    if depth > 2:
        return None
    if match := re.fullmatch(r'(&(?:mut~)?)(.*)', type):
        inner = match[2]
        if inner.startswith('[') and ';' not in inner:
            return _lists(inner[1:-1], fields, depth, match[1].replace('~', ' ') + '[{}]')
        found = values(inner, fields, depth)
        return found and [match[1].replace('~', ' ') + (f'({v})' if ' ' in v and '{' not in v else v) for v in found]
    if match := re.fullmatch(r'Vec<(.*)>', type):
        return _lists(match[1], fields, depth, 'vec![{}]')
    if match := re.fullmatch(r'Option<(.*)>', type):
        found = values(match[1], fields, depth + 1)
        return found and ['None'] + [f'Some({v})' for v in found[:4]]
    if match := re.fullmatch(r'\[(.*);(\d+)\]', type):
        found = values(match[1], fields, depth + 1)
        return found and [f'[{", ".join([v] * int(match[2]))}]' for v in found[:5]] if int(match[2]) <= 32 else None
    if type in fields:
        parts = {name: values(each, fields, depth + 1) for name, each in fields[type].items()}
        if all(parts.values()):
            return [f'{type} {{ ' + ', '.join(f'{n}: {v}' for n, v in zip(parts, case)) + ' }' for case in _simplest(parts.values(), 24)]
    return None


def _lists(type, fields, depth, form):
    found = values(type, fields, depth + 1)
    if not found:
        return None
    return [form.format(', '.join(items)) for items in ([], found[:1], found[1:2], found[:3], found[-2:-1] * 2, found[-1:] * 2)]


def _simplest(choices, limit):
    """Some of the ways to choose one from each list, those near the front of each list first."""
    choices = [c[:8] for c in choices]
    if len(choices) > 5:
        return [tuple(c[min(i, len(c) - 1)] for c in choices) for i in range(8)]
    ranked = sorted(itertools.product(*map(range, map(len, choices))), key=lambda at: (sum(at), at))
    return [tuple(c[i] for c, i in zip(choices, at)) for at in ranked[:limit]]


# A loop that keeps growing stops at a limit, and not when the machine is full. Kept on one line, so no line moves.
LIMIT = ('mod rox_limit { extern crate std; use std::{alloc::{GlobalAlloc, Layout, System}, sync::atomic::{AtomicUsize, Ordering::Relaxed}}; '
         'struct Limit; static USED: AtomicUsize = AtomicUsize::new(0); #[global_allocator] static LIMIT: Limit = Limit; '
         'unsafe impl GlobalAlloc for Limit { unsafe fn alloc(&self, l: Layout) -> *mut u8 { unsafe { '
         f'if USED.fetch_add(l.size(), Relaxed).saturating_add(l.size()) > {MEMORY << 20} {{ USED.fetch_sub(l.size(), Relaxed); return std::ptr::null_mut(); }} '
         'System.alloc(l) } } unsafe fn dealloc(&self, p: *mut u8, l: Layout) { unsafe { USED.fetch_sub(l.size(), Relaxed); System.dealloc(p, l) } } } }\n')


def _test(name, calls, mark):
    """A test that says which call panics first, and where."""
    tries = ' '.join(f'if tried({i}, &|| {{ let _ = {call}; }}) {{ return; }}' for i, call in enumerate(calls))
    return f'''
#[test] fn {name}() {{ extern crate std; use std::panic;
static AT: std::sync::Mutex<std::string::String> = std::sync::Mutex::new(std::string::String::new());
panic::set_hook(std::boxed::Box::new(|info| {{ let at = info.location().unwrap(); let mut said = std::string::ToString::to_string(info);
said = said.lines().skip(1).collect::<std::vec::Vec<_>>().join(" "); *AT.lock().unwrap() = std::format!("{{}}\\t{{}}\\t{{}}", at.file(), at.line(), said); }}));
fn tried(i: usize, call: &dyn std::ops::Fn()) -> bool {{ let failed = panic::catch_unwind(panic::AssertUnwindSafe(call)).is_err();
if failed {{ std::println!("\\n{mark}\\t{{}}\\t{{}}", i, AT.lock().unwrap()); }} failed }}
{tries} }}
'''


def find(crate, files, wanted):
    """`files` is the crate's text without tests, and `wanted` maps a key to its (file, function).

    Gives {key: {call, file, line, message}} for those that panicked, and a note if nothing could be tried.
    """
    rustc = shutil.which('rustc')
    if not rustc:
        return {}, 'Rox looks for examples with rustc, which isn\'t installed.'
    if word := outside(files):
        return {}, f'Rox didn\'t run this crate to look for examples, because it uses `{word}`.'
    fields, mark, tests = _open_structs(files), uuid.uuid4().hex, {}
    for key, (name, function) in wanted.items():
        if function.generic or not function.rattle:
            continue
        parameters, _ = signature(files[name], function)
        ordered = ([parameters.pop('self')] if 'self' in parameters else []) + list(parameters.values())
        choices = [values(type, fields) for type in ordered]
        if all(choices):
            tests[key] = name, f'rox_try_{len(tests)}', [f'{function.name}({", ".join(case)})' for case in _simplest(choices, CASES)]
    with tempfile.TemporaryDirectory(prefix='rox-') as folder:
        folder = pathlib.Path(folder)
        program = _compile(rustc, crate, files, tests, mark, folder)
        if not program:
            return {}, 'Rox couldn\'t build this crate with rustc to look for examples.' if tests else ''

        def run(key):
            name, test, calls = tests[key]
            guard = ['sandbox-exec', '-p', SANDBOX] if shutil.which('sandbox-exec') else []
            command = [*guard, program, '--nocapture', '--test-threads=1', '--exact', _path(name, crate.root) + test]
            with subprocess.Popen(command, cwd=folder, env={}, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL) as process:
                late = threading.Timer(SECONDS, process.kill)
                late.start()
                # The author's code may print without end, so we read only so much.
                out = process.stdout.read(1 << 20)
                process.kill()
                late.cancel()
            match = re.search(rf'^{mark}\t(\d+)\t(.*)\t(\d+)\t(.*)$', out.decode(errors='replace'), re.M)
            if not match:
                return None
            place = pathlib.Path(match[2])
            own = place.relative_to(folder).as_posix() if place.is_relative_to(folder) else ''
            return {'call': calls[int(match[1])], 'file': own, 'line': int(match[3]) if own else 0, 'message': match[4]}
        with ThreadPoolExecutor(4) as pool:
            return {key: found for key, found in zip(tests, pool.map(run, tests)) if found}, ''


def _path(name, root):
    """The module that a file is, as rustc's tests name it."""
    return '' if name == root else re.sub(r'(/mod)?\.rs$', '', name).replace('/', '::') + '::'


def _compile(rustc, crate, files, tests, mark, folder):
    """Build the crate with its tests, leaving out each test that doesn't compile. Gives the program, or None."""
    program = folder / 'tried'
    for _ in range(4):
        if not tests:
            return None
        lines = {}
        for name, text in files.items():
            text = text.rstrip('\n') + '\n' + (LIMIT if name == crate.root else '')
            for key, (own, test, calls) in tests.items():
                if own == name:
                    start = text.count('\n') + 1
                    text += _test(test, calls, mark)
                    lines[key] = name, start, text.count('\n') + 1
            (folder / name).parent.mkdir(parents=True, exist_ok=True)
            (folder / name).write_text(text)
        words = [w for feature in crate.features for w in ('--cfg', f'feature="{feature}"')]
        try:
            done = subprocess.run([rustc, '--test', '--edition', crate.edition, '--cap-lints=allow', '--error-format=json', '-Coverflow-checks=on',
                                   '-Cdebug-assertions=on', '-Cdebuginfo=0', *words, '-o', program, folder / crate.root],
                                  capture_output=True, text=True, timeout=120)
        except subprocess.TimeoutExpired:
            return None
        if done.returncode == 0:
            return program
        wrong = set()
        for line in done.stderr.splitlines():
            try:
                spans = json.loads(line).get('spans', [])
            except ValueError:
                continue
            for span in spans:
                wrong |= {key for key, (name, start, end) in lines.items() if folder / name == pathlib.Path(span['file_name']) and start <= span['line_start'] <= end}
        if not wrong:
            return None
        for key in wrong:
            del tests[key]
    return None
