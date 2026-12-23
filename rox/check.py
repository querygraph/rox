"""Decide, for each function of a crate, whether it is safe, whether it can panic, and whether its rules hold.

Rattle checks a function against its callees' promises. We make a private copy in which each function promises
never to panic, or to panic only when its rule says so. A function that breaks its promise loses it, and we
check again, now with its callers warned. We stop at the first build that proves all that is still promised.
"""

from dataclasses import asdict, dataclass, field
import bisect
import hashlib

from . import explain, rattle, rules as rule_book
from .conditions import as_module, settled
from .crate import marked_name
from .source import Copy, closing, functions, loops as loops_in, tokens, without_tests

DIALECT = '#![dialect(Rust)] '
ROOT = '#![targets("x86_64-linux")] '
DERIVES = '#![total(derives)] '
INVARIANTS = '''from RattleGenerated.Prelude use ThisTarget
mod invariants ⦃this_target : ThisTarget⦄ where

from Rattle.{crate}.crate.given use {given}
from RattleGenerated.Prelude use
    false, length, pos, true, ◌%◌, ◌*◌, ◌*ℤ◌, ◌+◌, ◌+ℤ◌, ◌-ℤ◌, ◌/◌, ◌<◌, ◌<ℤ◌, ◌↔◌, ◌≡◌, ◌≢◌, ◌≤◌, ◌≤ℤ◌, ◌⊎◌, ⊤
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
    proved: str = 'unknown'  # yes, no or unknown


@dataclass
class Verdict:
    file: str
    name: str
    line: int
    end_line: int
    safe: str = 'unknown'  # yes, no or unknown
    panics: str = 'unknown'  # never, only when its rule says, may, or unknown
    reasons: list = field(default_factory=list)
    rules: list = field(default_factory=list)
    id: str = ''  # its name, with `#2` and so on after the first of that name in a file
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
            'folder': str(crate.folder), 'file': name, 'files': sorted(crate.files)}


def check(crate, build=rattle.build):
    return _Check(crate, build).run()


class _Check:
    def __init__(self, crate, build):
        self.crate, self.build = crate, build
        self.files = {name: File(name, text, crate.features, name == crate.root) for name, text in crate.files.items()}
        self.verdicts, self.rules, self.reasons = {}, {}, {}
        self.open = set()  # functions that may panic
        self.dropped = set()  # rules that aren't proved
        self.const_eval = False
        self.each_type = False  # whether each type is marked for its derives, and not the crate
        self.partial = set()  # types whose derives we ask nothing of
        self.unmarked = set()  # functions that Rattle takes only without a mark
        self.plain = set()  # files that Rattle takes only without marks
        self.report = Report(str(crate.folder), {name: hashlib.sha256(text.encode()).hexdigest() for name, text in crate.files.items()}, [], [], [])
        fields = rule_book.structs({name: file.text for name, file in self.files.items()})
        for name, file in self.files.items():
            found, wrong = rule_book.read(file.text, file.functions, fields)
            self.report.refused += [Place(name, line, message) for line, message in wrong]
            for function, id in zip(file.functions, ids(file.functions)):
                key = name, function
                self.rules[key] = found[function]
                self.verdicts[key] = Verdict(name, function.name, file.line(function.start), file.line(function.end - 1),
                                             rules=[RuleVerdict(r.line, r.text) for r in found[function]], id=id,
                                             promise=rule_book.promise(file.text, function, found[function], fields),
                                             assumes_type_parameters=function.generic)
        self.names = {self._module(name) + f.rattle: key for key in self.verdicts for name, f in [key] if f.rattle}
        self.report.functions = list(self.verdicts.values())

    def _module(self, name):
        """What Rattle puts before the names of a file's functions."""
        if name == self.crate.root:
            return ''
        return ''.join(part + '-' for part in marked_name(name, '')[:-3].split('/'))

    def run(self):
        if any(self.files[name].plain != text for name, text in self.crate.files.items()):
            self.report.notes.append('Test code was left out.')
        key = 'c' + hashlib.sha256(f'{self.crate.folder}/{self.crate.root}'.encode()).hexdigest()[:12]
        plain, self.marked = key + '_safe', key + '_calm'
        package = rattle.Package(self.crate.root, {n: f.plain for n, f in self.files.items()}, self.crate.edition, self.crate.features)
        results = self.build({plain: package, self.marked: self._marked_package()})
        self.report.builds = 1
        if any('const_eval' in problem.message for problem in results[plain].problems):
            # Its constants run another crate's functions. That costs time, so we ask only when it is needed.
            package.const_eval = self.const_eval = True
            results = self.build({plain: package, self.marked: self._marked_package()})
            self.report.builds += 1
        if not self._safety(results[plain]):
            return self.report
        result = results[self.marked]
        while not result.proved:
            before = self._taken_back(), self.each_type
            stuck = next(filter(None, [self._learn(problem) for problem in result.problems]), None)
            if stuck or before == (self._taken_back(), self.each_type):
                self.report.notes.append('Rox couldn\'t confirm the rest: ' + (stuck or 'Rattle failed without saying where.'))
                break
            result = self.build({self.marked: self._marked_package()})[self.marked]
            self.report.builds += 1
        self._conclude(result.proved)
        return self.report

    def _taken_back(self):
        return sum(map(len, (self.open, self.dropped, self.partial, self.unmarked, self.plain)))

    def _safety(self, result):
        """Whether the author's own files are proved to have no undefined behavior."""
        if result.proved:
            for verdict in self.verdicts.values():
                verdict.safe = 'yes'
            return True
        for problem in result.problems:
            name = problem.file.removeprefix('src/')
            file = self.files.get(name)
            function = file and file.owner(file.starts[problem.line - 1] + problem.column - 1)
            if problem.goals and function:
                verdict = self.verdicts[name, function]
                verdict.safe = 'no'
                verdict.reasons += [Reason(g.line, explain.safety(g), g.text) for g in problem.goals]
            else:
                place = Place(name, problem.line, problem.message)
                if place not in self.report.refused:
                    self.report.refused.append(place)
        if any(v.safe == 'no' for v in self.verdicts.values()):
            self.report.notes.append('Rattle gives no verdict on a crate with an open safety question, so the rest isn\'t confirmed.')
        return False

    def _marked_package(self):
        self.copies, given = {}, []
        self.built_each_type = self.each_type
        files = {}
        root_is_plain = self.crate.root in self.plain
        for name, file in self.files.items():
            if name in self.plain:
                files[name] = file.plain
                continue
            root = name == self.crate.root
            marks = [(0, (ROOT + (DERIVES if not self.each_type else '') if root else '') + DIALECT)]
            # The crate's mark is taken back from a type, and a type's own is left out.
            word = '#[never_panics] ' if self.each_type else '#[partial] '
            marks += [(at, word) for at in file.types if ((name, at) in self.partial) != self.each_type]
            for function in file.functions:
                key = name, function
                kept = [r for r in self.rules[key] if (key, r) not in self.dropped]
                clauses = [f'ensures {{ {r.clause} }} ' for r in kept if r.kind == 'ensures']
                if key not in self.open | self.unmarked:
                    limits = [r.clause for r in kept if r.kind == 'panics']
                    if limits:
                        clauses.insert(0, f'panics_only_if {{ {" ⊎ ".join(limits)} }} ')
                    else:
                        marks.append((function.start, '#[never_panics] '))
                if clauses:
                    marks.append((function.body, ''.join(clauses)))
                loops = [r for r in kept if r.kind == 'invariant']
                if loops:
                    given.append((key, self._module(name) + function.rattle, loops))
            target = marked_name(name, self.crate.root)
            copy = Copy(file.text, marks)
            self.copies['src/' + target] = file, copy
            files[target] = copy.text
        return rattle.Package(self.crate.root if root_is_plain else 'lib.rt', files, self.crate.edition, self.crate.features,
                              self._invariants(given), self.const_eval)

    def _invariants(self, given):
        """The proof file that hands Rattle each loop's invariant. We keep which function each line is for."""
        self.invariant_lines = {}
        if not given:
            return ''
        text = INVARIANTS.format(crate=self.marked, given=', '.join(name + '-given' for _, name, _ in given))
        for key, name, loops in given:
            # Rattle wants each loop named. One without an invariant gets one that says nothing.
            by_loop = {loop.name: ['⊤'] for loop in loops_in(self.files[key[0]].text, key[1]) if loop.name}
            for rule in loops:
                if by_loop[rule.loop] == ['⊤']:
                    by_loop[rule.loop] = []
                by_loop[rule.loop].append(rule.clause)
            fields = ' '.join(f'loop-{loop} = λ now. {" × ".join(clauses)};' for loop, clauses in by_loop.items())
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
        return same[0] if len(same) == 1 and '-for-' in rattle_name else None

    def _ruled(self, last):
        """The one function of that last name with a rule on when it panics, and the rule's condition."""
        found = [(key[1].name, r.text) for key, rules in self.rules.items() for r in rules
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
            self.report.notes.append(f'Rattle can\'t say which functions in {file.name} never panic: {problem.message} (line {problem.line}).')
            return None
        if function is None:
            return None if self._exempt(file, offset) else f'{problem.message} ({file.name}, line {problem.line})'
        for goal in problem.goals:
            if goal.name.endswith('-allowed'):
                self.open.add(key)
                self._drop(key, ['panics'], None)
                self._explain(key, Reason(goal.line, explain.panic(goal, self._callee, self._ruled), goal.text))
            else:
                kind = 'invariant' if goal.name.startswith('loop-') else 'ensures'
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
            if key in self.open:
                verdict.panics = 'may'
            elif proved and key[0] not in self.plain and key not in self.unmarked:
                verdict.panics = 'only when its rule says' if limited else 'never'
            for rule, shown in zip(self.rules[key], verdict.rules):
                if (key, rule) in self.dropped:
                    shown.proved = 'no'
                elif proved and key[0] not in self.plain:
                    shown.proved = 'yes'
            verdict.reasons.sort(key=lambda r: r.line)
