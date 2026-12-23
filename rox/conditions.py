"""Settle each `cfg` in a file as Rattle does, for the marked copy, which can hold only `cfg(test)`.

The values are the ones in Rattle's compiler/syntax/expand/src/conditions.rt. What is left out becomes
spaces, so every line and column stays where it was. A `cfg` whose reach Rox can't tell stays, and then
Rattle refuses the copy. The author's own files, which decide what is safe, keep every `cfg`.
"""

import re

from .source import body_or_end, closing, tokens

VALUES = {'panic': {'abort'}, 'target_abi': {''}, 'target_env': {''}, 'target_arch': {'x86_64'}, 'target_endian': {'little'},
          'target_family': {'unix'}, 'target_has_atomic': {'8', '16', '32', '64', 'ptr'}, 'target_os': {'linux'},
          'target_pointer_width': {'64'}, 'target_vendor': {'unknown'}}
ITEMS = {'fn', 'mod', 'struct', 'enum', 'union', 'use', 'impl', 'static', 'const', 'unsafe', 'extern', 'trait', 'type', 'macro_rules', 'let', 'async'}


def _holds(words, features):
    """Whether a condition holds. `words` is used up from the left."""
    name = words.pop(0)
    if words[:1] == ['(']:
        words.pop(0)
        parts = []
        while words[0] != ')':
            parts.append(_holds(words, features))
            if words[0] == ',':
                words.pop(0)
        words.pop(0)
        return {'all': all(parts), 'any': any(parts), 'not': not all(parts)}[name]
    if words[:1] == ['=']:
        value = words[1].strip('"')
        del words[:2]
        return value in (features if name == 'feature' else VALUES.get(name, ()))
    return name in ('true', 'unix', 'debug_assertions')


def _reach(items, at):
    """The index of the last token of the item or statement at `at`, or None if we can't tell."""
    start = at
    if items[at].text == 'pub':
        at = closing(items, at + 1) + 1 if items[at + 1].text == '(' else at + 1
    call = items[at].kind == 'word' and items[at + 1].text == '!'
    if items[at].text == '{':
        return closing(items, at)
    if items[at].text not in ITEMS and not (call and at == start):
        return None  # such as a field, an argument or an arm of a `match`
    end = at
    if items[at].text in ('let', 'use', 'static', 'const', 'type') and items[at + 1].text != 'fn' and items[at + 1].text not in ('unsafe', 'extern', 'async'):
        while items[end].text != ';':
            end = closing(items, end) if items[end].text in '([{' else end
            end += 1
        return end
    end = body_or_end(items, at)
    if end is None:
        return None
    return closing(items, end) if items[end].text == '{' else end


def settled(text, features):
    """The text without the parts whose `cfg` doesn't hold."""
    items = tokens(text)
    blanks, i = [], 0
    while i < len(items):
        inner = items[i].text == '#' and items[i + 1:i + 2] and items[i + 1].text == '!'
        opening = i + 1 + bool(inner)
        if items[i].text != '#' or opening + 1 >= len(items) or items[opening].text != '[' or items[opening + 1].text not in ('cfg', 'cfg_attr'):
            i += 1
            continue
        end = closing(items, opening)
        words = [t.text for t in items[opening + 3:end]]
        # In a macro, what it is given can decide. One at the end of a call or a pattern is only passed on.
        if '$' in words or items[end + 1:end + 2] and items[end + 1].text in (')', ']', '}', ','):
            i = end + 1
            continue
        try:
            holds = _holds(words, features)
        except (IndexError, KeyError):
            i = end + 1
            continue
        if items[opening + 1].text == 'cfg_attr':
            if not holds:
                blanks.append((items[i].start, items[end].end))
            else:
                # Keep `#[` and `]`, and what is after the condition. Two attributes in one stay as they are.
                rest = items[end - len(words) + 1:end - 1] if words[0] == ',' else []
                if rest and not any(t.text == ',' and _outside(rest, j) for j, t in enumerate(rest)):
                    blanks += [(items[opening].end, rest[0].start), (rest[-1].end, items[end].start)]
            i = end + 1
            continue
        if inner:
            i = end + 1
            continue
        if holds:
            blanks.append((items[i].start, items[end].end))
            i = end + 1
            continue
        at = end + 1
        while at + 1 < len(items) and items[at].text == '#':
            at = closing(items, at + 1) + 1
        last = _reach(items, at) if at + 1 < len(items) else None
        if last is not None and last < len(items):
            blanks.append((items[i].start, items[last].end))
            i = last
        i += 1
    for start, end in blanks:
        text = text[:start] + re.sub(r'[^\n]', ' ', text[start:end]) + text[end:]
    return text


def _outside(items, at):
    return not sum((t.text in '([{') - (t.text in ')]}') for t in items[:at] if t.kind == 'mark')


def as_module(text, is_root):
    """The text as a `.rt` file can say it. There, `core` and `alloc` go by the name of `std`."""
    items = tokens(text)
    own = {items[i + 1].text for i in range(len(items) - 1) if items[i].text == 'mod'}
    blanks, names = [], []
    for i, token in enumerate(items):
        words = [t.text for t in items[i:i + 5]]
        if is_root and words == ['#', '!', '[', 'no_std', ']']:
            blanks.append((token.start, items[i + 4].end))
        elif words[:2] == ['#', '['] and words[2] in ('rustfmt', 'clippy', 'diagnostic', 'miri') and words[3:4] == ['::']:
            blanks.append((token.start, items[closing(items, i + 1)].end))  # a `.rt` file has no attributes for other tools
        elif words[:2] == ['extern', 'crate'] and words[2:4] in (['core', ';'], ['alloc', ';'], ['std', ';']):
            blanks.append((token.start, items[i + 3].end))
        elif token.text in ('core', 'alloc') and words[1:2] == ['::'] and token.text not in own:
            before = items[i - 1].text if i else ''
            if before != '::' or i < 2 or items[i - 2].kind != 'word' or items[i - 2].text in ('use', 'in', 'as', 'return', 'impl', 'for', 'dyn', 'mut'):
                names.append((token.start, token.end))
    for start, end in blanks:
        text = text[:start] + re.sub(r'[^\n]', ' ', text[start:end]) + text[end:]
    for start, end in names:
        text = text[:start] + 'std'.ljust(end - start) + text[end:]
    return text
