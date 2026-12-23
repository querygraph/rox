"""Leave out of a crate all that needs another crate that Rattle can't read, so that the rest can still be checked.

What is left has to mean what it meant before. So we follow names. A name is lost if it comes from the missing
crate, or if its item needs a lost name. An item that needs one is cut, and a function whose body alone needs one
keeps its header and is set aside. We compare words and not meanings, so we lose too much rather than too little.
Where a name could be lost without a word that shows it, such as in `use other::*`, we stop.
"""

from dataclasses import dataclass, field

from .source import body_or_end, closing, tokens

ITEMS = {'fn', 'mod', 'struct', 'enum', 'union', 'use', 'impl', 'static', 'const', 'trait', 'type', 'macro_rules', 'extern'}
BEFORE = {'pub', 'unsafe', 'async', 'default', 'extern', 'const', 'crate', 'safe'}
KNOWN = {'allow', 'automatically_derived', 'cfg', 'cfg_attr', 'cold', 'default', 'deny', 'deprecated', 'derive', 'doc', 'expect', 'export_name', 'forbid', 'global_allocator',
         'ignore', 'inline', 'link', 'link_name', 'link_section', 'macro_export', 'macro_use', 'must_use', 'no_mangle', 'non_exhaustive', 'panic_handler', 'path', 'repr',
         'rustfmt', 'clippy', 'diagnostic', 'miri', 'should_panic', 'target_feature', 'test', 'track_caller', 'unsafe', 'warn'}
# Derives known to write only an impl of their own trait. Another could write methods that nothing here names.
ONLY_THEIR_TRAIT = {'Serialize', 'Deserialize'}
# Another type's value has to be there for one of these to matter, and then a lost name shows it.
BY_ARGUMENT = {'From', 'TryFrom'}


class Stop(Exception):
    """Something needs the missing crate in a way that we can't cut."""


@dataclass
class Lost:
    names: set = field(default_factory=set)
    methods: set = field(default_factory=set)  # these count only after a `.` or a `::`


@dataclass
class Found:
    lost: Lost
    cuts: dict = field(default_factory=dict)  # for each file, the start and end of what is left out
    asides: set = field(default_factory=set)  # the file and the offset of the name of each function whose body is lost


class _Item:
    def __init__(self, items, at, stop):
        self.items, self.first, self.attributes = items, at, []
        while at < stop and items[at].text == '#':
            opening = at + 1 + (items[at + 1].text == '!')
            end = closing(items, opening)
            if items[at + 1].text != '!':
                self.attributes.append((at, end))
            else:
                self.first = end + 1  # it is about the file
            at = end + 1
        self.start = at
        while at < stop and (items[at].text in BEFORE or items[at].kind == 'text' or items[at].text == '('):
            following = items[at + 1].text if at + 1 < stop else ''
            if items[at].text == '(':
                at = closing(items, at)
            elif items[at].text == 'extern' and following == 'crate' or items[at].text == 'const' and following not in ('fn', 'unsafe', 'async', 'extern'):
                break
            at += 1
        self.at, self.kind, self.name, self.block = at, '', None, None
        if at >= stop:
            self.end = stop - 1
            return
        self.kind = items[at].text if items[at].text in ITEMS else 'call' if at + 1 < stop and items[at + 1].text == '!' else 'other'
        self.name = items[at + 1] if at + 1 < stop and items[at + 1].kind == 'word' else None
        if self.kind == 'macro_rules':
            self.name = items[at + 2]
        if self.kind in ('use', 'static', 'const', 'type', 'extern'):
            end = at
            while end < stop and items[end].text != ';':
                end = (closing(items, end) if items[end].text in ('(', '[', '{') else end) + 1
        else:
            end = body_or_end(items, at)
            end = stop - 1 if end is None or end >= stop else end
            if self.kind == 'call' and items[end].text != '{':
                end = next((i for i in range(at, end) if items[i].text == '{'), end)
            if items[end].text == '{':
                self.block = end
                end = closing(items, end)
                if self.kind in ('call', 'macro_rules') and end + 1 < stop and items[end + 1].text == ';':
                    end += 1
        self.end = min(end, stop - 1)


def _split(items, at, stop):
    found = []
    while at < stop:
        item = _Item(items, at, stop)
        found.append(item)
        at = max(item.end, at) + 1
    return found


def _word(token):
    return token.text.removeprefix('r#')


def _loses(items, start, end, lost):
    """Whether any word from `start` up to `end` is lost."""
    for i in range(start, end):
        if items[i].kind == 'word':
            word = _word(items[i])
            if word in lost.names or word in lost.methods and i and items[i - 1].text in ('.', '::'):
                return True
        elif items[i].kind in ('text', 'raw') and '{' in items[i].text:  # a name in a format string
            if any(word in items[i].text for word in lost.names):
                return True
    return False


def _parts(items, start, end):
    """The parts of a `use`, each with its start, its end and the name that it brings, or `*`."""
    found, at = [], start
    while at < end:
        stop = at
        while stop < end and items[stop].text != ',':
            stop = closing(items, stop) + 1 if items[stop].text == '{' else stop + 1
        group = next((i for i in range(at, stop) if items[i].text == '{'), None)
        if group is not None:
            inside = _parts(items, group + 1, closing(items, group))
            found += [(a, b, items[group - 2].text if name == 'self' and group > 1 else name, [*items[at:group], *path]) for a, b, name, path in inside]
        elif stop > at:
            found.append((at, stop, _word(items[stop - 1]), items[at:stop]))
        at = stop + 1
    return found


def traits(sources):
    """The names of all items in a crate's files, and the methods of each trait."""
    names, methods = set(), {}
    for text in sources:
        items = tokens(text)
        for i in range(len(items) - 1):
            word, following = items[i].text, _word(items[i + 1])
            if word in ('struct', 'enum', 'union', 'type', 'fn', 'const', 'static', 'mod', 'as'):
                names.add(following)
            elif word == 'macro_rules' and i + 2 < len(items):
                names.add(items[i + 2].text)
            elif word == 'trait' and items[i + 1].kind == 'word':
                names.add(following)
                block = body_or_end(items, i)
                if block is not None and items[block].text == '{':
                    end = closing(items, block)
                    methods.setdefault(following, set()).update(_word(items[j + 1]) for j in range(block, end) if items[j].text == 'fn')
    return names, methods


def without(files, missing, before=None):
    """What to leave out of `files`. `missing` maps the name of each missing crate to the texts of it and all that it uses.

    `before` is what the crates that we do have lost themselves. Raises Stop if we can't tell what to leave out.
    """
    lost = Lost(set(missing) | (before.names if before else set()), set(before.methods) if before else set())
    known = {crate: traits(sources) for crate, sources in missing.items()}
    read = {name: tokens(text) for name, text in files.items()}
    while True:
        size = len(lost.names), len(lost.methods)
        found = Found(lost, {name: [] for name in files})
        for name, items in read.items():
            _walk(items, _split(items, 0, len(items)), name, found, missing, known)
        if size == (len(lost.names), len(lost.methods)):
            return found


def _walk(items, inside, file, found, missing, known, owner=None):
    """`owner` is the impl that these items are in. Returns whether all of it has to go."""
    lost = found.lost

    def cut(first, last):
        found.cuts[file].append((items[first].start, items[last].end))

    def stop(item, why):
        raise Stop(file, item.items[item.start].start, why)

    for item in inside:
        if not item.kind:
            continue
        whole = range(item.start, item.end + 1)
        if item.kind == 'use':
            _use(item, file, cut, stop, found, missing, known)
            continue
        if item.kind == 'extern' and items[item.at + 1].text == 'crate':
            if _word(items[item.at + 2]) in missing:
                lost.names.add(_word(items[item.end - 1]))
                cut(item.first, item.end)
            continue
        if item.kind == 'macro_rules':
            if _loses(items, item.at, item.end + 1, lost):
                lost.names.add(item.name.text)
            continue
        gone = _attributes(item, cut, lost, missing)
        if item.kind in ('call', 'other'):
            if gone or _loses(items, item.start, item.end + 1, lost):
                stop(item, 'a macro here writes items with it')
        elif item.kind == 'mod':
            if gone:
                stop(item, 'an attribute here changes a whole module')
            if item.block:
                _walk(items, _split(items, item.block + 1, item.end), file, found, missing, known)
        elif item.kind == 'fn':
            header = item.block if item.block is not None else item.end
            if gone or _loses(items, item.at, header, lost):
                if owner == 'trait':
                    return True
                (lost.methods if owner else lost.names).add(_word(item.name))
                cut(item.first, item.end)
            elif item.block is not None and _loses(items, item.block, item.end, lost):
                found.asides.add((file, item.name.start))
        elif item.kind == 'impl':
            _impl(item, gone, file, cut, found, missing, known)
        elif item.kind == 'extern':
            if gone or _loses(items, item.start, item.end + 1, lost):
                stop(item, 'a block of foreign functions needs it')
        elif gone or any(_loses(items, i, i + 1, lost) and not _is_cut(found.cuts[file], items[i]) for i in whole):
            if owner == 'trait':
                return True
            (lost.methods if owner else lost.names).add(_word(item.name))
            cut(item.first, item.end)
    return False


def _is_cut(cuts, token):
    return any(start <= token.start < end for start, end in cuts)


def _impl(item, gone, file, cut, found, missing, known):
    items, lost = item.items, found.lost
    header = range(item.at + 1, item.block)
    split = next((i for i in header if items[i].text == 'for' and items[i + 1].text != '<'), None)
    where = next((i for i in header if items[i].text == 'where'), item.block)
    parameters = item.at  # the end of `<..>` after `impl`
    if items[item.at + 1].text == '<':
        depth = 0
        for parameters in header:
            depth += (items[parameters].text == '<') - (items[parameters].text == '>')
            if not depth:
                break
    generic = {items[i].text for i in range(item.at + 1, parameters) if items[i - 1].text in ('<', ',', 'const')}
    of = split + 1 if split else parameters + 1
    if not gone and not _loses(items, item.at, item.block, lost):
        kept = len(found.cuts[file])
        gone = _walk(items, _split(items, item.block + 1, item.end), file, found, missing, known, 'trait' if split else 'type')
        if not gone:
            return
        del found.cuts[file][kept:]
    cut(item.first, item.end)
    if split:
        depth, path = 0, []
        for i in range(parameters + 1, split):
            depth += (items[i].text == '<') - (items[i].text == '>')
            if items[i].kind == 'word' and not depth:
                path.append(_word(items[i]))
        if any(word in lost.names for word in path) or path and path[-1] in BY_ARGUMENT:
            return
    # Without this impl, a call on its type could mean something else. So all that names the type goes too.
    if not _loses(items, of, where, lost):
        lost.names.update(_word(items[i]) for i in range(of, where) if items[i].kind == 'word' and items[i].text[0].isupper() and items[i].text not in generic)
        if not _loses(items, of, where, lost):
            raise Stop(file, items[item.start].start, 'an impl for a built-in type needs it')


def _attributes(item, cut, lost, missing):
    """Cut what a missing derive needs. Returns whether an attribute could change the item itself."""
    def is_help(at):
        return _word(items[at + 2]) in missing and items[at + 3].text != '::'

    items, gone, helped = item.items, False, False
    for at, end in item.attributes:
        word = _word(items[at + 2])
        if word == 'derive':
            parts = _parts(items, at + 4, end - 1)
            for start, stop, name, path in parts:
                if any(_word(t) in lost.names for t in path):
                    helped |= name in ONLY_THEIR_TRAIT
                    gone |= name not in ONLY_THEIR_TRAIT
                    cut(start, stop if stop < end - 1 else stop - 1)
        elif word == 'cfg_attr':
            gone |= _loses(items, at + 2, end, lost)
        elif word not in KNOWN and not is_help(at):
            gone = True
    helps = [at for at, _ in item.attributes if is_help(at)]
    if helped:  # then `#[serde(default)]` is only for the derive to read
        helps += [i for i in range(item.start, item.end) if items[i].text == '#' and items[i + 1].text == '[' and is_help(i)]
        for at in helps:
            cut(at, closing(items, at + 1))
    else:
        gone |= bool(helps)
    return gone


def _use(item, file, cut, stop, found, missing, known):
    items, lost = item.items, found.lost
    parts = _parts(items, item.at + 1, item.end)
    going = []
    for start, end, name, path in parts:
        words = [_word(t) for t in path if t.kind == 'word']
        if words and words[0] in missing:
            if name == '*':
                stop(item, f'`use {words[0]}::*` could bring in any name')
            names, methods = known[words[0]]
            source = words[-3] if len(words) > 2 and words[-2] == 'as' else words[-1]
            if source in methods:
                lost.methods |= methods[source]
            elif source[0].isupper() and source not in names and missing[words[0]]:
                stop(item, f'Rox can\'t find `{source}` in `{words[0]}`')
        elif not any(word in lost.names for word in words):
            continue
        going.append((start, end))
        if name not in ('_', '*', 'self'):
            lost.names.add(name)
    if len(going) == len(parts) and parts:
        cut(item.first, item.end)
    else:
        for start, end in going:
            cut(start, end if items[end].text == ',' else end - 1)
