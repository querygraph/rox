"""Find the functions in a Rust file, and make copies of it with marks added.

This isn't a Rust parser. It decides what to list and where to put a mark, never what is proved.
A mark in the wrong place makes Rattle refuse the copy.
"""

from dataclasses import dataclass
import re

TOKEN = re.compile(r'''
    (?P<skip>\s+|//[^\n]*)
  | (?P<raw>(?:b|c)?r(?P<hashes>\#*)".*?"(?P=hashes))
  | (?P<text>(?:b|c)?"(?:[^"\\]|\\.)*")
  | (?P<char>b?'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[^}]*\}|.))')
  | (?P<lifetime>'\w+)
  | (?P<word>(?:r\#)?[^\W\d]\w*)
  | (?P<number>\d\w*(?:\.\d\w*)?)
  | (?P<mark>->|=>|::|\|\||.)
''', re.X | re.S)
PAIRS = {'(': ')', '[': ']', '{': '}'}


@dataclass(frozen=True)
class Token:
    kind: str
    text: str
    start: int
    end: int


@dataclass(frozen=True)
class Function:
    name: str
    start: int  # the offset of its first word, such as `pub`
    body: int  # the offset of the body's opening brace
    end: int
    generic: bool  # whether it, or its impl, has type parameters
    rattle: str  # Rattle's name for it, or nothing if Rox can't tell
    owner: str  # the type that `self` has, or nothing
    name_at: int = 0  # the offset of its name


def tokens(text):
    found, at = [], 0
    while at < len(text):
        if text.startswith('/*', at):
            at = _comment_end(text, at)
            continue
        match = TOKEN.match(text, at)
        if match.lastgroup != 'skip':
            kind = next(k for k in ('raw', 'text', 'char', 'lifetime', 'word', 'number', 'mark') if match[k] is not None)
            found.append(Token(kind, match[0], at, match.end()))
        at = match.end()
    return found


def _comment_end(text, at):
    depth = 0
    for match in re.compile(r'/\*|\*/').finditer(text, at):
        depth += 1 if match[0] == '/*' else -1
        if not depth:
            return match.end()
    return len(text)


def closing(items, at):
    """The index of the bracket that closes the one at `at`."""
    waiting = []
    for i in range(at, len(items)):
        if items[i].kind != 'mark':
            continue
        if items[i].text in PAIRS:
            waiting.append(PAIRS[items[i].text])
        elif waiting and items[i].text == waiting[-1]:
            waiting.pop()
            if not waiting:
                return i
    return len(items) - 1


def body_or_end(items, at):
    """The index of the first `{` or `;` that no other bracket holds, or None."""
    while at < len(items):
        if items[at].kind == 'mark':
            if items[at].text in '{;}':
                return at
            if items[at].text in '([':
                at = closing(items, at)
        at += 1
    return None


def without_tests(text):
    """Blank out each item under `#[cfg(test)]` or `#[test]`, and keep every line where it was."""
    items = tokens(text)
    cuts, i = [], 0
    while i < len(items):
        words = [t.text for t in items[i:i + 7]]
        if words == ['#', '[', 'cfg', '(', 'test', ')', ']'] or words[:4] == ['#', '[', 'test', ']']:
            end = body_or_end(items, closing(items, i + 1) + 1)
            if end is not None and items[end].text == '{':
                end = closing(items, end)
            if end is not None:
                cuts.append((items[i].start, items[end].end))
                i = end
        i += 1
    for start, end in reversed(cuts):
        text = text[:start] + re.sub(r'[^\n]', ' ', text[start:end]) + text[end:]
    return text


def functions(text):
    items = tokens(text)
    found = []

    def walk(at, stop, path, generic, prefix, owner):
        while at < stop:
            word = items[at].text if items[at].kind == 'word' else ''
            following = items[at + 1] if at + 1 < stop else None
            if word == 'macro_rules':
                at = closing(items, body_or_end(items, at) or stop - 1)
            elif word in ('impl', 'mod', 'trait') and (block := body_or_end(items, at)) and items[block].text == '{':
                end = closing(items, block)
                name = _owner(items[at + 1:block], word)
                known = prefix is not None and not (word == 'impl' and any(t.text == 'for' for t in items[at + 1:block]))
                walk(block + 1, end, path + [name], word == 'trait' or _has_types(items[at + 1:block]),
                     prefix + (['impl', name] if word == 'impl' else [name]) if known else None, name if word == 'impl' else '')
                at = end
            elif word == 'fn' and following and following.kind == 'word':
                block = body_or_end(items, at)
                if block is None:
                    return
                if items[block].text == '{':
                    end = closing(items, block)
                    found.append(Function('::'.join(path + [following.text]), items[_first_word(items, at)].start, items[block].start,
                                          items[end].end, generic or _has_types(items[at + 2:block]),
                                          '-'.join(prefix + [following.text]) if prefix is not None else '', owner, following.start))
                    walk(block + 1, end, path + [following.text], generic, None, '')
                    block = end
                at = block
            at += 1

    walk(0, len(items), [], False, [], '')
    return found


def macros(text):
    """The functions that each `macro_rules` in a file writes, with their places in the macro. A name that it is given isn't known."""
    items, found = tokens(text), {}
    for i, token in enumerate(items):
        if token.text == 'macro_rules' and i + 3 < len(items) and items[i + 1].text == '!':
            inside = slice(items[i + 3].end, items[closing(items, i + 3)].start)
            found[items[i + 2].text] = functions(' ' * inside.start + text[inside])
    return found


def called(text, offset):
    """The name of the outermost macro whose call is around an offset, or None."""
    items, i = tokens(text), 0
    while i + 2 < len(items):
        if items[i].text == 'macro_rules':
            i = closing(items, body_or_end(items, i) or i)
        elif items[i].kind == 'word' and items[i + 1].text == '!' and items[i + 2].text in ('(', '[', '{'):
            end = closing(items, i + 2)
            if items[i].start <= offset < items[end].end:
                return items[i].text
            i = end
        i += 1
    return None


def thread_impls(text):
    """The start, end and words of each `unsafe impl` of `Send` or `Sync`, which has no body to prove."""
    items, found = tokens(text), []
    for i in range(len(items) - 1):
        if (items[i].text, items[i + 1].text) == ('unsafe', 'impl') and (block := body_or_end(items, i)) and items[block].text == '{':
            end, words = closing(items, block), [t.text for t in items[i + 1:block]]
            if end == block + 1 and 'for' in words:
                at = words.index('for')
                if words[at - 1] in ('Send', 'Sync') and '!' not in words[:at]:
                    of = next((w for w in words[at + 1:] if w[0].isalpha() and w not in ('dyn', 'mut', 'const')), '')
                    found.append((items[i].start, items[end].end, f'unsafe impl {words[at - 1]} for {of}'))
    return found


def _first_word(items, at):
    """The index where the item whose `fn` is at `at` begins, after its attributes."""
    while at and (items[at - 1].text in ('pub', 'const', 'async', 'unsafe', 'extern', 'default') or items[at - 1].kind == 'text'):
        at -= 1
    if at and items[at - 1].text == ')':
        opening = at - 1
        while items[opening].text != '(':
            opening -= 1
        if items[opening - 1].text == 'pub':
            return _first_word(items, opening - 1)
    return at


def _owner(head, word):
    """The name to show for an `impl`, `mod` or `trait`."""
    if word != 'impl':
        return head[0].text
    if head and head[0].text == '<':
        head = head[_angles(head):]
    for i, token in enumerate(head):
        if token.text == 'for' and head[i + 1:i + 2] != [] and head[i + 1].text != '<':
            head = head[i + 1:]
            break
    name = ''
    for token in head:
        if token.text in ('<', 'where'):
            break
        if token.kind == 'word' and token.text not in ('mut', 'dyn'):
            name = token.text
    return name or 'impl'


def _angles(head):
    depth = 0
    for i, token in enumerate(head):
        depth += (token.text == '<') - (token.text == '>')
        if not depth:
            return i + 1
    return len(head)


def _has_types(head):
    if any(token.text == 'impl' for token in head):
        return True
    if not head or head[0].text != '<':
        return False
    inside = head[1:_angles(head) - 1]
    return any(t.kind == 'word' and (i == 0 or inside[i - 1].text == ',') and t.text != 'const'
               for i, t in enumerate(inside))


@dataclass(frozen=True)
class Loop:
    name: str  # what Rattle calls it
    start: int
    kind: str = ''  # while, for or loop
    condition: str = ''  # a `while`'s, if it isn't a `while let`


def loops(text, function):
    """The loops of a function, but not those of a function inside it."""
    items = [t for t in tokens(text) if function.body <= t.start < function.end]
    inner = [f for f in functions(text) if function.body < f.start < function.end]
    found = []
    for i, token in enumerate(items):
        if token.kind != 'word' or token.text not in ('while', 'for', 'loop') or any(f.start <= token.start < f.end for f in inner):
            continue
        if token.text == 'for' and items[i + 1].text == '<':
            continue
        label = items[i - 2] if i > 1 and items[i - 1].text == ':' and items[i - 2].kind == 'lifetime' else None
        stop = next((t.start for t in items[i:] if t.text in ('in', '{')), function.end)
        words = [t.text for t in items[i + 1:] if t.start < stop and t.kind == 'word' and t.text not in ('let', 'mut', 'ref', 'Some', 'Ok')]
        name = label.text[1:] if label else 'loop-' + words[0] if words else ''
        condition = ''
        if token.text == 'while' and items[i + 1].text != 'let' and (block := body_or_end(items, i + 1)) is not None:
            condition = text[items[i + 1].start:items[block].start].strip()
        found.append(Loop(name, label.start if label else token.start, token.text, condition))
    return found


class Copy:
    """A file with text inserted, which can map a position back."""

    def __init__(self, text, insertions):
        self.insertions = sorted(insertions)
        parts, at = [], 0
        for offset, extra in self.insertions:
            parts += [text[at:offset], extra]
            at = offset
        self.text = ''.join(parts + [text[at:]])

    def original(self, line, column):
        """The offset in the file of a line and column of the copy."""
        lines = self.text.split('\n')
        at = sum(len(l) + 1 for l in lines[:line - 1]) + column - 1
        for offset, extra in self.insertions:
            if offset >= at:
                break
            at = max(offset, at - len(extra))
        return at
