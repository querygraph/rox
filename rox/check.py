"""Decide, for each function of a crate, whether it is safe, whether it can panic, and whether its rules hold.

Rattle checks a function against its callees' promises. We make a private copy in which each function promises
never to panic, or to panic only when its rule says so. A function that breaks its promise loses it, and we
check again, now with its callers warned. We stop at the first build that proves all that is still promised.
"""

from dataclasses import asdict, dataclass, field
import bisect
import hashlib
import re

from . import examples, explain, rounds, without, rattle, rules as rule_book
from .conditions import as_module, settled
from .crate import marked_name
from .source import Copy, called, closing, functions, loops as loops_in, macros, thread_impls, tokens, without_tests

DIALECT = '#![dialect(Rust)] '
ROOT = '#![targets("x86_64-linux")] '
DERIVES = '#![total(derives)] '
INVARIANTS = '''from RattleGenerated.Prelude use ThisTarget
mod invariants ⦃this_target : ThisTarget⦄ where

from Rattle.{crate}.crate.given use {given}
from RattleGenerated.Prelude use
    false, length, pos, true, ◌%◌, ◌*◌, ◌*ℤ◌, ◌+◌, ◌+ℤ◌, ◌-◌, ◌-ℤ◌, ◌/◌, ◌<◌, ◌<ℤ◌, ◌↔◌, ◌≡◌, ◌≢◌, ◌≤◌, ◌≤ℤ◌, ◌⊎◌, ⊤
'''


@dataclass
class Reason:
    line: int
    message: str
    goal: str = ''


@dataclass
class RuleVerdict:
    line: int
    text: str
    proved: str = 'unknown'  # yes, no, unknown, or not asked for a `decreases` without `ends`


@dataclass
class Verdict:
    file: str
    name: str
    line: int
    end_line: int
    safe: str = 'unknown'  # yes, yes if the functions set aside are, no, or unknown
    panics: str = 'unknown'  # never, only when its rule says, may, or unknown
    reasons: list = field(default_factory=list)
    rules: list = field(default_factory=list)
    id: str = ''  # its name, with `#2` and so on after the first of that name in a file
    ends: str = 'not asked'  # or yes, no or unknown
    example: dict | None = None  # a call that panics, with the place and the message
    promise: dict | None = None  # what a person approves
    # Rattle assumes that the methods of a type parameter don't panic.
    assumes_type_parameters: bool = False


@dataclass
class Place:
    file: str
    line: int
    message: str


@dataclass
class Report:
    folder: str
    sources: dict  # the SHA-256 of each file that was checked
    functions: list
    refused: list  # places that Rattle or Rox can't read
    notes: list
    aside: list = field(default_factory=list)  # functions that every other answer takes to be safe
    approvals: list = field(default_factory=list)  # how each rule in an exported file stands
    builds: int = 0

    def data(self):
        return {'format': 'rox-check-1'} | asdict(self)


class File:
    def __init__(self, name, whole, features, is_root):
        self.name = name
        self.plain = without_tests(whole)
        # The same length, so that a place in one is the same place in the other.
        self.text = as_module(settled(self.plain, features), is_root)
        self.starts = [0] + [i + 1 for i, c in enumerate(self.text) if c == '\n']
        self.functions = functions(self.text)
        self.types = _types(self.text)

    def line(self, offset):
        return bisect.bisect_right(self.starts, offset)

    def owner(self, offset):
        """The innermost function around an offset."""
        around = [f for f in self.functions if f.start <= offset < f.end]
        return max(around, key=lambda f: f.start, default=None)


def _types(text):
    """Where each `struct` and `enum` with a derive begins and ends. A mark there is for the impls that it derives."""
    items, found = tokens(text), {}
    for i, token in enumerate(items):
        if token.kind == 'word' and token.text in ('struct', 'enum') and i + 1 < len(items) and items[i + 1].kind == 'word':
            at = i
            while at and items[at - 1].text in ('pub', ')', '(', 'crate', 'super', 'in'):
                at -= 1
            start = at
            while at and items[at - 1].text == ']':
                depth, at = 1, at - 1
                while at and depth:
                    at -= 1
                    depth += (items[at].text == ']') - (items[at].text == '[')
                at -= 1  # the `#`
                if items[at + 2].text == 'derive':
                    end = next((j for j in range(i, len(items)) if items[j].text in ('{', ';')), len(items) - 1)
                    found[items[start].start] = items[closing(items, end) if items[end].text == '{' else end].end - 1
                    break
    return found


def _list(names):
    names = [f'`{name}`' for name in dict.fromkeys(names)]
    if len(names) > 4:
        names[3:] = [f'{len(names) - 3} others']
    return names[0] if len(names) == 1 else ', '.join(names[:-1]) + ' and ' + names[-1]


def ids(functions):
    seen, found = {}, []
    for function in functions:
        seen[function.name] = seen.get(function.name, 0) + 1
        found.append(function.name + (f'#{seen[function.name]}' if seen[function.name] > 1 else ''))
    return found


def outline(crate, name):
    """The functions of one file, with their places in bytes. This proves nothing."""
    file, text = File(name, crate.files[name], crate.features, name == crate.root), crate.files[name]
    at = lambda offset: len(text[:offset].encode())
    return {'format': 'rox-functions-1', 'proof': False, 'source': hashlib.sha256(text.encode()).hexdigest(),
            'functions': [{'id': id, 'name': f.name.split('::')[-1], 'shown': f.name, 'bytes': [at(f.start), at(f.end)],
                           'nameBytes': [at(f.name_at), at(f.name_at + len(f.name.split('::')[-1]))]}
                          for f, id in zip(file.functions, ids(file.functions))],
            'folder': str(crate.folder), 'file': name, 'files': sorted(_texts(crate))}


def _closure(crate):
    """All the crates that a crate uses, itself or through others."""
    found, waiting = {}, list(crate.uses.values())
    while waiting:
        each = waiting.pop()
        if each.name not in found:
            found[each.name] = each
            waiting += each.uses.values()
    return list(found.values())


def _texts(crate):
    return crate.files | crate.beside


def check(crate, build=rattle.build, ends=False, tried=False):
    """The report on a crate. With `ends`, also say which functions always return, which takes a few more builds.

    With `tried`, also run the functions that may panic, to find an input that shows it."""
    checking = _Check(crate, build)
    report = checking.run(ends)
    if tried:
        checking.find_examples()
    return report


class _Check:
    def __init__(self, crate, build, others=None):
        self.crate, self.build = crate, build
        self.others = {} if others is None else others  # the check of each crate that this one uses, by its name and version
        self.present = {}  # those of them that Rattle could read, by the name that this crate has for each
        self.lost, self.cuts = None, {}  # the names that need one that it couldn't read, and what we leave out for them
        self.proved = None  # the plain copy that Rattle took, and the marked one if it did
        self.files = {name: File(name, text, crate.features, name == crate.root) for name, text in crate.files.items()}
        self.verdicts, self.rules, self.reasons = {}, {}, {}
        self.open = set()  # functions that may panic
        self.dropped = set()  # rules that aren't proved
        self.const_eval = False
        self.aside = set()  # functions whose bodies Rattle can't prove safe or can't read
        self.unshared = {}  # each `unsafe impl` of `Send` or `Sync` that Rattle can't confirm, by its file and place
        self.ending = set()  # functions that have to end, once we know which never panic
        self.fields = {}
        self.each_type = False  # whether each type is marked for its derives, and not the crate
        self.partial = set()  # types whose derives we ask nothing of
        self.unmarked = set()  # functions that Rattle takes only without a mark
        self.plain = set()  # files that Rattle takes only without marks
        self.report = Report(str(crate.folder), {name: hashlib.sha256(text.encode()).hexdigest() for name, text in _texts(crate).items()}, [], [], [])
        fields = rule_book.structs({name: file.text for name, file in self.files.items()})
        self.fields = fields
        for name, file in self.files.items():
            found, wrong = rule_book.read(file.text, file.functions, fields)
            self.report.refused += [Place(name, line, message) for line, message in wrong]
            for function, id in zip(file.functions, ids(file.functions)):
                key = name, function
                self.rules[key] = found[function]
                self.verdicts[key] = Verdict(name, function.name, file.line(function.start), file.line(function.end - 1),
                                             rules=[RuleVerdict(r.line, r.text, 'not asked' if r.kind == 'decreases' else 'unknown') for r in found[function]], id=id,
                                             promise=rule_book.promise(file.text, function, found[function], fields),
                                             assumes_type_parameters=function.generic)
        self.names = {self._module(name) + f.rattle: key for key in self.verdicts for name, f in [key] if f.rattle}
        self.report.functions = list(self.verdicts.values())

    def _module(self, name):
        """What Rattle puts before the names of a file's functions."""
        if name == self.crate.root:
            return ''
        return ''.join(part + '-' for part in marked_name(name, '')[:-3].split('/'))

    def run(self, ends=False):
        if any(self.files[name].plain != text for name, text in self.crate.files.items()):
            self.report.notes.append('Test code was left out.')
        if not self._check_others():
            return self.report
        key = 'c' + hashlib.sha256(f'{self.crate.folder}/{self.crate.root}'.encode()).hexdigest()[:12]
        plain, self.marked = key + '_safe', key + '_calm'
        results = self._build(plain, self.marked)
        while not results[plain].proved:
            if any('const_eval' in problem.message for problem in results[plain].problems) and not self.const_eval:
                # Its constants run another crate's functions. That costs time, so we ask only when it is needed.
                self.const_eval = True
            elif not self._set_aside(results[plain].problems):
                return self.report
            results = self._build(plain, self.marked)
        for key, verdict in self.verdicts.items():
            if not self._is_aside(key):
                verdict.safe = 'yes, if' if self._supposes() else 'yes'
        if self._supposes():
            self.report.aside = [{'file': key[0], 'id': self.verdicts[key].id} for key in self.verdicts if key in self.aside]
            self.report.aside += [{'file': name, 'id': words, 'line': self.files[name].line(start)} for (name, start, _), words in self.unshared.items()]
            self.report.aside += [{'file': '', 'id': f'{each["crate"]}::{each["id"]}', 'crate': each['crate']} for each in self._others_aside()]
            self.report.notes.append(f'This assumes that {_list([each['id'] for each in self.report.aside])} {"is" if len(self.report.aside) == 1 else "are"} safe, which Rox couldn\'t confirm.')
        result = results[self.marked]
        while not result.proved:
            before = self._taken_back(), self.each_type
            stuck = next(filter(None, [self._learn(problem) for problem in result.problems]), None)
            if stuck or before == (self._taken_back(), self.each_type):
                self.report.notes.append('Rox couldn\'t confirm the rest: ' + (stuck or 'Rattle failed without saying where.'))
                break
            result = self._build(self.marked)[self.marked]
        self.proved = self.built[plain], self.built[self.marked if result.proved else plain]
        self._conclude(result.proved)
        if ends and result.proved:
            self._find_ending()
        return self.report

    def _check_others(self):
        """Check the crates that this one uses, those that don't use each other at once. False if we can't go on."""
        waiting = {crate.name: crate for crate in self._closure() if crate.name not in self.others}
        while waiting:
            ready = [crate for crate in waiting.values() if not any(used.name in waiting for used in crate.uses.values())]
            checks = [_Check(crate, None, self.others) for crate in ready]

            def job(each):
                def run(ask):
                    each.build = ask
                    if not each.crate.unread:
                        each.run()
                return run
            for error in rounds.run([job(each) for each in checks], self.build):
                if error:
                    raise error
            for each in checks:
                self.others[each.crate.name] = each
                del waiting[each.crate.name]
        self.present = {name: crate for name, crate in self.crate.uses.items() if self.others[crate.name].proved}
        absent = {name: crate for name, crate in self.crate.uses.items() if name not in self.present}
        lost = [self.others[crate.name].lost for crate in self._uses() if self.others[crate.name].lost]
        if (absent or lost) and not self._leave_out(absent, lost):
            return False
        if self.crate.script:
            self.report.notes.append(f'{self.crate.name or "This crate"} has a build script, which Rox doesn\'t run. A `cfg` that it sets is taken to be off.')
        if self.present:
            self.report.notes += [each for used in self._uses() for each in self.others[used.name].report.notes if 'build script' in each and each not in self.report.notes]
            if not self.crate.name:
                self.report.notes.append(f'Checked together with {", ".join(sorted(used.name for used in self._uses()))}.')
        return True

    def _leave_out(self, absent, lost):
        """Leave out what needs the crates in `absent`, or what those that we have lost themselves. False if we can't."""
        def sources(crate):
            # A macro can name a module, so we look in every file that is there, and not only in those we know of.
            return [text for each in [crate, *_closure(crate)] if each.root
                    for text in {path: path.read_text(errors='replace') for path in each.folder.rglob('*.rs')}.values()]

        before = without.Lost(set().union(*(each.names for each in lost)), set().union(*(each.methods for each in lost)))
        names = _list(absent) if absent else 'other crates'
        why = [f'Rattle gives no verdict on {crate.name}, because {crate.unread}.' if crate.unread else f'Rattle gives no verdict on {crate.name}.'
               + ''.join(f' {p.file} line {p.line}: {p.message}.' for p in self.others[crate.name].report.refused[:1]) for crate in absent.values()]
        self.report.notes += why
        try:
            found = without.without({name: file.text for name, file in self.files.items()}, {name: sources(crate) for name, crate in absent.items()}, before)
        except without.Stop as stop:
            name, offset, reason = stop.args
            self.report.refused.append(Place(name, self.files[name].line(offset), f'this needs {names}, and Rox can\'t leave it out: {reason}'))
            self.report.notes.append('So nothing here is confirmed.')
            return False
        self.lost, self.cuts = found.lost, found.cuts
        for key, verdict in self.verdicts.items():
            name, function = key
            if (name, function.name_at) in found.asides or self._is_cut(name, function.start):
                self.aside.add(key)
                self._explain(key, Reason(verdict.line, f'this needs {names}, or something here that does'))
        if self.aside or any(self.cuts.values()):
            self.report.notes.append(f'Rox left out what needs {names}, and checked the rest.')
        return True

    def _is_cut(self, name, offset):
        return any(start <= offset < end for start, end in self.cuts.get(name, ()))

    def _closure(self):
        return _closure(self.crate)

    def _uses(self):
        """The crates that this one uses, and those that they use, without the ones that Rattle can't read."""
        found, waiting = {}, list(self.present.values())
        while waiting:
            crate = waiting.pop()
            if crate.name not in found:
                found[crate.name] = crate
                waiting += self.others[crate.name].present.values()
        return list(found.values())

    def _others_aside(self):
        return [{'crate': crate.name.split()[0], 'id': each['id']} for crate in self._uses() for each in self.others[crate.name].report.aside if not each.get('crate')]

    def _supposes(self):
        """Whether an answer here takes something to be safe that wasn't confirmed."""
        return bool(self.aside or self.unshared or self._others_aside())

    def find_examples(self):
        if self.crate.uses:
            self.report.notes.append('Rox doesn\'t look for examples in a crate that uses others yet.')
            return
        if self.aside or self.unshared or any(v.safe != 'yes' for v in self.verdicts.values()):
            self.report.notes.append('Rox runs a crate to look for examples only if all of it is proved safe.')
            return
        files = {name: file.plain for name, file in self.files.items()}
        found, note = examples.find(self.crate, files, {key: key for key, v in self.verdicts.items() if v.panics == 'may'})
        for key, example in found.items():
            self.verdicts[key].example = example
        if note:
            self.report.notes.append(note)

    def _find_ending(self):
        """Ask each function that has to be free of panics to end too, and take back what isn't proved."""
        self.ending = {key for key, v in self.verdicts.items() if v.panics == 'never' and not any(r.kind == 'panics' for r in self.rules[key])}
        asked = set(self.ending)
        for key, verdict in self.verdicts.items():
            verdict.ends = 'unknown'
        while self.ending:
            before = len(self.ending)
            result = self._build(self.marked)[self.marked]
            if result.proved:
                break
            for problem in result.problems:
                self._learn_ending(problem)
            if before == len(self.ending):
                self.report.notes.append('Rox couldn\'t find out which functions end.')
                return
        for key in asked:
            verdict = self.verdicts[key]
            verdict.ends = 'yes' if key in self.ending else 'no'
            for rule, shown in zip(self.rules[key], verdict.rules):
                if rule.kind == 'decreases':
                    shown.proved = verdict.ends

    def _learn_ending(self, problem):
        if problem.file == 'proofs/Invariants.antt':
            key = self.invariant_lines.get(problem.line)
            for each in [key] if key else set(self.invariant_lines.values()):
                self._not_ending(each, Reason(self.verdicts[each].line, explain.refusal(problem.message)))
        elif problem.file in self.copies:
            file, copy = self.copies[problem.file]
            key = file.name, file.owner(copy.original(problem.line, problem.column))
            if key[1]:
                for reason in [Reason(g.line, explain.ending(g, self._callee)) for g in problem.goals] or [
                        Reason(problem.line, 'it may call itself without end' if 'recursive' in problem.message else problem.message)]:
                    self._not_ending(key, reason)

    def _not_ending(self, key, reason):
        self.ending.discard(key)
        self._explain(key, Reason(reason.line, 'may not end: ' + reason.message, reason.goal))

    def _measures(self, key):
        """The measure of each loop of a function that has to end, or None if a loop has none."""
        file, found = self.files[key[0]], {}
        for loop in loops_in(file.text, key[1]):
            if loop.kind == 'for':
                continue
            given = next((r.clause for r in self.rules[key] if r.kind == 'decreases' and r.loop == loop.name), None)
            given = given or rule_book.likely_measure(loop, file.text, key[1], self.fields)
            if not given or not loop.name:
                self._not_ending(key, Reason(file.line(loop.start), 'say what falls on each turn of this loop, as in `//@ decreases high - low`' + ('' if loop.name else ', and give it a label')))
                return None
            found[loop.name] = given
        return found

    def _taken_back(self):
        return sum(map(len, (self.open, self.dropped, self.partial, self.unmarked, self.plain)))

    def _build(self, *names):
        self.report.builds += 1
        self.built = getattr(self, 'built', {})
        for name in names:
            package = self._marked_package() if name == self.marked else self._plain_package()
            package.uses, package.called = self._packages(name == self.marked), self.crate.library
            self.built[name] = package
        return self.build({name: self.built[name] for name in names})

    def _packages(self, marked):
        return {name: self.others[crate.name].proved[marked] for name, crate in self.present.items()}

    def _is_aside(self, key):
        """Whether a function, or one that it is inside, is set aside."""
        return any(name == key[0] and f.start <= key[1].start and key[1].end <= f.end for name, f in self.aside)

    def _without_aside(self, file, text):
        """The text with the body of each function that is set aside left empty, and what goes in its place.

        A body that never returns fits any type, and promises its callers nothing. So what is proved about them
        holds for the real body too, if that is safe.
        """
        marks = []
        for name, function in self.aside:
            if name == file.name and not self._is_cut(name, function.start) and not any(n == name and f.start < function.start and function.end <= f.end for n, f in self.aside):
                inside = slice(function.body + 1, function.end - 1)
                text = text[:inside.start] + re.sub(r'[^\n]', ' ', text[inside]) + text[inside.stop:]
                marks.append((inside.start, ' loop {} '))
        for name, start, end in [*self.unshared, *((file.name, *cut) for cut in self.cuts.get(file.name, ()))]:
            if name == file.name:
                text = text[:start] + re.sub(r'[^\n]', ' ', text[start:end]) + text[end:]
        return text, marks

    def _plain_package(self):
        self.plain_copies = {file.name: Copy(*self._without_aside(file, file.plain)) for file in self.files.values()}
        return rattle.Package(self.crate.root, {name: copy.text for name, copy in self.plain_copies.items()}, self.crate.edition,
                              self.crate.features, const_eval=self.const_eval)

    def _set_aside(self, problems):
        """Set aside each function with a problem in its body. If there is none, say what stopped us, and return False."""
        before, stops = len(self.aside) + len(self.unshared), []
        for problem in problems:
            name = problem.file.removeprefix('src/')
            file = self.files.get(name)
            offset = file and self.plain_copies[name].original(problem.line, problem.column)
            function = file and file.owner(offset)
            if function and (name, function) not in self.aside and (problem.goals or offset > function.body):
                self.aside.add((name, function))
            if function and (problem.goals or offset > function.body):
                key = name, function
                if problem.goals:
                    self.verdicts[key].safe = 'no'
                for reason in [Reason(g.line, explain.safety(g), g.text) for g in problem.goals] or [Reason(problem.line, explain.unread(problem.message))]:
                    self._explain(key, reason)
            elif not file or not (self._set_macro_aside(file, offset, problem) or self._unshare(file, offset)):
                stops.append(Place(name, problem.line, problem.message))
        if len(self.aside) + len(self.unshared) > before:
            return True
        self.report.refused += [place for i, place in enumerate(stops) if place not in stops[:i]]
        self.report.notes.append('Rattle gives no verdict on this crate, so nothing else in it is confirmed.')
        return False

    def _set_macro_aside(self, file, offset, problem):
        """Set aside the functions that a macro of this crate wrote where the problem is. False if that sets nothing new aside."""
        before = len(self.aside)
        macro = called(file.plain, offset)
        found = [(name, f) for name, each in self.files.items() for f in macros(each.plain).get(macro, [])] if macro else []
        last = re.search(r'^`[^`]*?(\w+)` ', problem.message) if problem.goals else None
        found = [key for key in found if last and key[1].name.split('::')[-1] == last[1]] or found
        for key in found:
            name, function = key
            if key not in self.verdicts:
                id = f'{macro}!::{function.name.split("::")[-1]}'
                same = sum(v.file == name and v.id.split('#')[0] == id for v in self.verdicts.values())
                line = self.files[name].line
                self.rules[key] = []
                self.verdicts[key] = Verdict(name, id, line(function.start), line(function.end - 1), id=id + (f'#{same + 1}' if same else ''),
                                             assumes_type_parameters=function.generic)
                self.report.functions.append(self.verdicts[key])
            self.aside.add(key)
            if problem.goals:
                self.verdicts[key].safe = 'no'
            message = explain.safety(problem.goals[0]) if problem.goals else explain.unread(problem.message)
            self._explain(key, Reason(self.verdicts[key].line, f'{message}, where {file.name} line {problem.line} uses `{macro}!`'))
        return len(self.aside) > before

    def _unshare(self, file, offset):
        """Leave out an `unsafe impl` of `Send` or `Sync`. It has no code, and code that needs it no longer builds without it."""
        for start, end, words in thread_impls(file.plain):
            if start <= offset < end:
                self.unshared[file.name, start, end] = words
                return True
        return False

    def _marked_package(self):
        self.copies, given = {}, []
        self.built_each_type = self.each_type
        files = {}
        root_is_plain = self.crate.root in self.plain
        for name, file in self.files.items():
            if name in self.plain:
                files[name] = Copy(*self._without_aside(file, file.plain)).text
                continue
            root = name == self.crate.root
            marks = [(0, (ROOT + (DERIVES if not self.each_type else '') if root else '') + DIALECT)]
            # The crate's mark is taken back from a type, and a type's own is left out.
            word = '#[never_panics] ' if self.each_type else '#[partial] '
            text, bodies = self._without_aside(file, file.text)
            marks += bodies
            marks += [(at, word) for at in file.types if not self._is_cut(name, at) and ((name, at) in self.partial) != self.each_type]
            for function in file.functions:
                key = name, function
                if self._is_aside(key):
                    continue
                kept = [r for r in self.rules[key] if (key, r) not in self.dropped]
                measures = self._measures(key) if key in self.ending else None
                clauses = [f'ensures {{ {r.clause} }} ' for r in kept if r.kind == 'ensures']
                if key not in self.open | self.unmarked:
                    limits = [r.clause for r in kept if r.kind == 'panics']
                    if limits:
                        clauses.insert(0, f'panics_only_if {{ {" ⊎ ".join(limits)} }} ')
                    else:
                        marks.append((function.start, '#[total] ' if key in self.ending else '#[never_panics] '))
                if clauses:
                    marks.append((function.body, ''.join(clauses)))
                loops = [r for r in kept if r.kind == 'invariant']
                if loops or measures:
                    given.append((key, self._module(name) + function.rattle, loops, measures or {}))
            target = marked_name(name, self.crate.root)
            copy = Copy(text, marks)
            self.copies['src/' + target] = file, copy
            files[target] = copy.text
        return rattle.Package(self.crate.root if root_is_plain else 'lib.rt', files, self.crate.edition, self.crate.features,
                              self._invariants(given), self.const_eval)

    def _invariants(self, given):
        """The proof file that hands Rattle each loop's invariant. We keep which function each line is for."""
        self.invariant_lines = {}
        if not given:
            return ''
        text = INVARIANTS.format(crate='THIS_CRATE', given=', '.join(name + '-given' for _, name, _, _ in given))
        for key, name, loops, measures in given:
            # Rattle wants each loop named. One without an invariant gets one that says nothing.
            by_loop = {loop.name: ['⊤'] for loop in loops_in(self.files[key[0]].text, key[1]) if loop.name}
            for rule in loops:
                if by_loop[rule.loop] == ['⊤']:
                    by_loop[rule.loop] = []
                by_loop[rule.loop].append(rule.clause)
            fields = ' '.join(f'{loop} = λ now. {" × ".join(clauses)};' for loop, clauses in by_loop.items())
            fields += ''.join(f' {loop}-measure = λ now. {measure};' for loop, measure in measures.items())
            text += f'\nabbrev pub {name} {{𝓁}} : {name}-given {{𝓁, _}}\n{name} = record {{ {fields} }}\n'
            last = text.count('\n')
            self.invariant_lines |= {last - 1: key, last: key}
        return text

    def _callee(self, rattle_name):
        """The author's name for a function that Rattle names, if it is one of theirs."""
        if key := self.names.get(rattle_name):
            return key[1].name
        last = rattle_name.split('-')[-1]
        same = [f.name for _, f in self.verdicts if f.name.split('::')[-1] == last]
        if len(same) == 1 and '-for-' in rattle_name:
            return same[0]
        others = [f.name for used in self._uses() for _, f in self.others[used.name].verdicts if f.name.split('::')[-1] == last]
        return others[0] if len(others) == 1 and not same else None

    def _ruled(self, last):
        """The one function of that last name with a rule on when it panics, and the rule's condition."""
        checks = [self, *(self.others[used.name] for used in self._uses())]
        found = [(key[1].name, r.text) for each in checks for key, rules in each.rules.items() for r in rules
                 if r.kind == 'panics' and key[1].name.split('::')[-1] == last]
        return found[0] if len(found) == 1 else None

    def _learn(self, problem):
        """Take back what this problem shows to be too much. Returns a message if we can't."""
        if problem.file == 'proofs/Invariants.antt':
            key = self.invariant_lines.get(problem.line)
            if key:
                return self._drop(key, ['invariant'], explain.refusal(problem.message))
            keys = set(self.invariant_lines.values())
            for key in keys:
                self._drop(key, ['invariant'], problem.message)
            return None if keys else problem.message
        if problem.file not in self.copies:
            return f'{problem.message} ({problem.file}, line {problem.line})'
        file, copy = self.copies[problem.file]
        offset = copy.original(problem.line, problem.column)
        function = file.owner(offset)
        key = file.name, function
        if not problem.goals:
            if function and offset <= function.body and any((key, r) not in self.dropped for r in self.rules[key]):
                return self._drop(key, ['panics', 'ensures'], explain.refusal(problem.message))
            if function and key not in self.open | self.unmarked and 'cfg' not in problem.message:
                # Such as a `drop` that calls itself. Its callers are then checked as callers of one that may panic.
                self.unmarked.add(key)
                self._drop(key, ['panics', 'ensures', 'invariant'], None)
                self._explain(key, Reason(problem.line, f'Rattle can\'t say whether this panics: {problem.message}'))
                return None
            if function is None and 'cfg' not in problem.message:
                if self._exempt(file, offset):
                    return None
                if not self.built_each_type:
                    # A type with no derives can't be exempted. One that holds itself has a drop that isn't known to end.
                    self.each_type, self.partial = True, set()
                    return None
            # Such as a `cfg`, which only an `.rs` file can use.
            self.plain.add(file.name)
            note = f'Rattle can\'t say which functions in {file.name} never panic: {problem.message}'
            if not any(each.startswith(note) for each in self.report.notes):
                self.report.notes.append(f'{note} (line {problem.line}).')
            return None
        if function is None:
            return None if self._exempt(file, offset) else f'{problem.message} ({file.name}, line {problem.line})'
        for goal in problem.goals:
            if goal.name.endswith('-allowed'):
                self.open.add(key)
                self._drop(key, ['panics'], None)
                self._explain(key, Reason(goal.line, explain.panic(goal, self._callee, self._ruled), goal.text))
            else:
                kind = 'invariant' if re.search('-(init|preserved)$', goal.name) else 'ensures'
                rules = [r for r in self.rules[key] if r.kind == kind and (key, r) not in self.dropped]
                if not rules:
                    if any(r.kind == kind for r in self.rules[key]):
                        continue
                    return f'{problem.message} ({file.name}, line {problem.line})'
                self._drop(key, [kind], explain.rule(goal))
        return None

    def _exempt(self, file, offset):
        """Ask nothing of the derives of the type at an offset, or just below it. False if that isn't new."""
        line = file.line(offset)
        at = next((start for start, end in file.types.items() if file.line(start) - 3 <= line <= file.line(end)), None)
        if at is None or (file.name, at) in self.partial:
            return False
        self.partial.add((file.name, at))
        return True

    def _drop(self, key, kinds, message):
        for rule in self.rules[key]:
            if rule.kind in kinds and (key, rule) not in self.dropped:
                self.dropped.add((key, rule))
                if message:
                    self._explain(key, Reason(rule.line, message))

    def _explain(self, key, reason):
        reasons = self.verdicts[key].reasons
        if all((r.line, r.message) != (reason.line, reason.message) for r in reasons):
            reasons.append(reason)

    def _conclude(self, proved):
        for key, verdict in self.verdicts.items():
            limited = any(r.kind == 'panics' for r in self.rules[key])
            if self._is_aside(key):
                continue
            if key in self.open:
                verdict.panics = 'may'
            elif proved and key[0] not in self.plain and key not in self.unmarked:
                verdict.panics = 'only when its rule says' if limited else 'never'
            for rule, shown in zip(self.rules[key], verdict.rules):
                if rule.kind == 'decreases':
                    continue
                if (key, rule) in self.dropped:
                    shown.proved = 'no'
                elif proved and key[0] not in self.plain:
                    shown.proved = 'yes'
            verdict.reasons.sort(key=lambda r: r.line)
