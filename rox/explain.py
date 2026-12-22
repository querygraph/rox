"""Say in plain words why a goal is open.

Each sentence keeps to what the goal states. An expression that doesn't read as the author's own is left out.
"""

import re

BITS = {'2 ^ 8': 'u8', '2 ^ 16': 'u16', '2 ^ 32': 'u32', '2 ^ 64': 'u64', '2 ^ 128': 'u128', 'address_space target': 'usize'}
OPERATIONS = {'add': 'addition', 'sub': 'subtraction', 'mul': 'multiplication', 'neg': 'negation'}


def _own(text):
    """A goal's expression as the author would write it, or None."""
    text = text.strip()
    while text.startswith('(') and text.endswith(')') and _balanced(text[1:-1]):
        text = text[1:-1].strip()
    text = re.sub(r'\b(?:args|loop-\w+)\.', '', text)
    text = re.sub(r'\.(?:now|old)\b', '', text)
    text = re.sub(r'\bpos (\d+)', r'\1', text)
    text = re.sub(r'([-+*/])ℤ', r'\1', text).replace('≤', '<=').replace('≡', '==')
    text = re.sub(r'\blength (\w+(?:\.\w+)*)', r'\1.len()', text)
    if re.search(r'[^\w\s.+*/<=>()-]|\w-\w|\.result|\.value|field-|\b[a-z_]\w* \w', text):
        return None
    return text


def _balanced(text):
    depth = 0
    for c in text:
        depth += (c == '(') - (c == ')')
        if depth < 0:
            return False
    return not depth


def panic(goal, callees):
    """Why a function may panic. `callees` maps Rattle's names of the file's functions to the author's."""
    name = goal.name.removesuffix('-allowed')
    premise = goal.text.split(' → ')[0]
    step = re.split(r'!', name)[-1]
    # We gave this promise to each open function of the file, so the goal is a call of one.
    if premise == '(⟦⊤⟧)':
        called = re.sub(r'-\d+$', '', step)
        return f'calls `{callees.get(called, called)}`, which may panic'
    if re.search(r'assert(?:_eq|_ne)?!', name):
        return 'the assertion may fail'
    if (macro := re.search(r'\b(panic|unreachable|todo|unimplemented)!', name)):
        return f'may reach `{macro[1]}!`'
    kind = step.split('-')[0]
    if kind == 'sub' and (match := re.fullmatch(r'\((.*) < (.*)\)', premise)):
        left, right = _own(match[1]), _own(match[2])
        return 'the subtraction may go below zero' + (f', when `{left} < {right}`' if left and right else '')
    if kind in OPERATIONS:
        what = f'the {OPERATIONS[kind]} may overflow'
        if match := re.fullmatch(r'\(\(([^()]*)\) ≤ (.*)\)', premise):
            total, size = _own(match[2]), BITS.get(match[1])
            return what + (f', when `{total}` doesn\'t fit in `{size}`' if total and size else '')
        if match := re.fullmatch(r'\(Not \(FitsBits (\d+) (.*)\)\)', premise):
            total = _own(match[2])
            return what + (f', when `{total}` doesn\'t fit in `i{match[1]}`' if total else '')
        return what
    if kind in ('div', 'rem'):
        divisor = re.match(r'\(+(.*?) ≡ (?:pos )?0\)', premise)
        own = divisor and _own(divisor[1])
        return 'may divide by zero' + (f', when `{own} == 0`' if own else '') + (', or overflow' if 'FitsBits' in premise else '')
    if kind in ('shl', 'shr'):
        match = re.fullmatch(r'\((\d+) ≤ (.*)\)', premise)
        own = match and _own(match[2])
        return 'the shift may be too far' + (f', when `{own} >= {match[1]}`' if own else '')
    if kind == 'check_bound':
        match = re.search(r'where index = (.*), len = length (.*)\)$', premise)
        index, items = (_own(match[1]), _own(match[2])) if match else (None, None)
        if index and items:
            return f'the index may be out of bounds, when `{index} >= {items}.len()`'
        return 'the index may be out of bounds'
    if kind in ('checked_subslice', 'checked_subslice_mut'):
        return 'the slice\'s range may be out of bounds'
    if kind in ('unwrap', 'expect'):
        empty = 'an `Err`' if 'Err' in premise else '`None`' if 'None' in premise else 'an empty value'
        return f'`{kind}` may meet {empty}'
    return f'`{kind}` may panic, as far as Rox can tell'


def safety(goal):
    match = re.fullmatch(r'(.*?)-requires(?:-.*)?', goal.name)
    if match:
        return f'`{match[1]}` has a condition for safe use that isn\'t proved'
    return f'a step here isn\'t proved safe ({goal.name})'
