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
    start: int
    name_at: int
    body: int  # the offset of the body's opening brace
    end: int
    generic: bool  # whether it, or its impl, has type parameters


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


def _block(items, at):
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
            end = _block(items, closing(items, i + 1) + 1)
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

    def walk(at, stop, path, generic):
        while at < stop:
            word = items[at].text if items[at].kind == 'word' else ''
            following = items[at + 1] if at + 1 < stop else None
            if word == 'macro_rules':
                at = closing(items, _block(items, at) or stop - 1)
            elif word in ('impl', 'mod', 'trait') and (block := _block(items, at)) and items[block].text == '{':
                end = closing(items, block)
                walk(block + 1, end, path + [_owner(items[at + 1:block], word)],
                     word == 'trait' or _has_types(items[at + 1:block]))
                at = end
            elif word == 'fn' and following and following.kind == 'word':
                block = _block(items, at)
                if block is None:
                    return
                if items[block].text == '{':
                    end = closing(items, block)
                    found.append(Function('::'.join(path + [following.text]), items[at].start, following.start, items[block].start,
                                          items[end].end, generic or _has_types(items[at + 2:block])))
                    walk(block + 1, end, path + [following.text], generic)
                    block = end
                at = block
            at += 1

    walk(0, len(items), [], False)
    return found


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


def closure_marks(text, at, clause):
    """The insertions that give the closure at `at` a clause. Its body has to be a block then."""
    items = [t for t in tokens(text) if t.start >= at]
    i = 0
    while items[i].text in ('move', 'async', 'static'):
        i += 1
    if items[i].text == '|':
        i += 1
        while items[i].text != '|':
            i = closing(items, i) + 1 if items[i].text in PAIRS else i + 1
    elif items[i].text != '||':
        return None
    i += 1
    if items[i].text in ('->', '{'):
        return [(items[_block(items, i)].start, clause + ' ')]
    first = last = i
    while last < len(items) and not (items[last].kind == 'mark' and items[last].text in ',;)]}'):
        last = closing(items, last) + 1 if items[last].text in PAIRS else last + 1
    return [(items[first].start, clause + ' { '), (items[last - 1].end, ' }')]


class Copy:
    """A file with a first line of its own and text inserted, which can map a position back."""

    def __init__(self, text, first_line, insertions):
        self.first_line = first_line
        self.insertions = sorted(insertions)
        parts, at = [first_line + '\n'], 0
        for offset, extra in self.insertions:
            parts += [text[at:offset], extra]
            at = offset
        self.text = ''.join(parts + [text[at:]])

    def original(self, line, column):
        """The offset in the file of a line and column of the copy."""
        lines = self.text.split('\n')
        at = sum(len(l) + 1 for l in lines[:line - 1]) + column - 1 - len(self.first_line) - 1
        for offset, extra in self.insertions:
            if offset >= at:
                break
            at = max(offset, at - len(extra))
        return at
