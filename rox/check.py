"""Decide, for each function of a crate, whether it is safe, whether it can panic, and whether its rules hold.

Rattle checks a function against its callees' promises. We make a private copy in which each function promises
never to panic, or to panic only when its rule says so. A function that breaks its promise loses it, and we
check again, now with its callers warned. We stop at the first build that proves all that is still promised.
"""

from dataclasses import asdict, dataclass, field
import bisect
import hashlib

from . import explain, rattle, rules as rule_book
from .crate import marked_name
from .source import Copy, functions, tokens, without_tests

DIALECT = '#![dialect(Rust)] '
ROOT = '#![targets("x86_64-linux")] #![total(derives)] ' + DIALECT
INVARIANTS = '''from RattleGenerated.Prelude use ThisTarget
mod invariants ⦃this_target : ThisTarget⦄ where

from Rattle.{crate}.crate.given use {given}
from RattleGenerated.Prelude use
    false, length, pos, true, ◌%◌, ◌*◌, ◌*ℤ◌, ◌+◌, ◌+ℤ◌, ◌-ℤ◌, ◌/◌, ◌<◌, ◌<ℤ◌, ◌↔◌, ◌≡◌, ◌≢◌, ◌≤◌, ◌≤ℤ◌, ◌⊎◌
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
    def __init__(self, name, whole):
        self.name = name
        self.text = without_tests(whole)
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
    """Where each `struct` and `enum` begins and ends, so that we can mark one whose derives aren't total."""
    items, found = tokens(text), []
    for i, token in enumerate(items):
        if token.kind == 'word' and token.text in ('struct', 'enum') and i + 1 < len(items) and items[i + 1].kind == 'word':
            at = i
            while at and items[at - 1].text in ('pub', ')', '(', 'crate', 'super', 'in'):
                at -= 1
            found.append(items[at].start)
    return found


def check(crate, build=rattle.build):
    return _Check(crate, build).run()


class _Check:
    def __init__(self, crate, build):
        self.crate, self.build = crate, build
        self.files = {name: File(name, text) for name, text in crate.files.items()}
        self.verdicts, self.rules, self.reasons = {}, {}, {}
        self.open = set()  # functions that may panic
        self.dropped = set()  # rules that aren't proved
        self.partial = set()  # types whose derives we ask nothing of
        self.plain = set()  # files that Rattle takes only without marks
        self.report = Report(str(crate.folder), {name: hashlib.sha256(text.encode()).hexdigest() for name, text in crate.files.items()}, [], [], [])
        fields = rule_book.structs({name: file.text for name, file in self.files.items()})
        for name, file in self.files.items():
            found, wrong = rule_book.read(file.text, file.functions, fields)
            self.report.refused += [Place(name, line, message) for line, message in wrong]
            module = self._module(name)
            for function in file.functions:
                key = name, function
                self.rules[key] = found[function]
                self.verdicts[key] = Verdict(name, function.name, file.line(function.start), file.line(function.end - 1),
                                             rules=[RuleVerdict(r.line, r.text) for r in found[function]],
                                             assumes_type_parameters=function.generic)
        self.names = {self._module(name) + f.rattle: key for key in self.verdicts for name, f in [key] if f.rattle}
        self.report.functions = list(self.verdicts.values())

    def _module(self, name):
        """What Rattle puts before the names of a file's functions."""
        if name == self.crate.root:
            return ''
        return ''.join(part + '-' for part in marked_name(name, '')[:-3].split('/'))

    def run(self):
        if any(self.files[name].text != text for name, text in self.crate.files.items()):
            self.report.notes.append('Test code was left out.')
        key = 'c' + hashlib.sha256(f'{self.crate.folder}/{self.crate.root}'.encode()).hexdigest()[:12]
        plain, self.marked = key + '_safe', key + '_calm'
        package = rattle.Package(self.crate.root, {n: f.text for n, f in self.files.items()}, self.crate.edition, self.crate.features)
        results = self.build({plain: package, self.marked: self._marked_package()})
        self.report.builds = 1
        if not self._safety(results[plain]):
            return self.report
        result = results[self.marked]
        while not result.proved:
            before = len(self.open) + len(self.dropped) + len(self.partial) + len(self.plain)
            stuck = next(filter(None, [self._learn(problem) for problem in result.problems]), None)
            if stuck or before == len(self.open) + len(self.dropped) + len(self.partial) + len(self.plain):
                self.report.notes.append('Rox couldn\'t confirm the rest: ' + (stuck or 'Rattle failed without saying where.'))
                break
            result = self.build({self.marked: self._marked_package()})[self.marked]
            self.report.builds += 1
        self._conclude(result.proved)
        return self.report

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
        files = {}
        root_is_plain = self.crate.root in self.plain
        for name, file in self.files.items():
            if name in self.plain:
                files[name] = file.text
                continue
            root = name == self.crate.root
            marks = [(0, ROOT if root else DIALECT)] + [(at, '#[partial] ') for at in file.types if (name, at) in self.partial]
            for function in file.functions:
                key = name, function
                kept = [r for r in self.rules[key] if (key, r) not in self.dropped]
                clauses = [f'ensures {{ {r.clause} }} ' for r in kept if r.kind == 'ensures']
                if key not in self.open:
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
                              self._invariants(given))

    def _invariants(self, given):
        """The proof file that hands Rattle each loop's invariant. We keep which function each line is for."""
        self.invariant_lines = {}
        if not given:
            return ''
        text = INVARIANTS.format(crate=self.marked, given=', '.join(name + '-given' for _, name, _ in given))
        for key, name, loops in given:
            by_loop = {}
            for rule in loops:
                by_loop.setdefault(rule.loop, []).append(rule.clause)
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

    def _learn(self, problem):
        """Take back what this problem shows to be too much. Returns a message if we can't."""
        if problem.file == 'proofs/Invariants.antt':
            key = self.invariant_lines.get(problem.line)
            if key:
                return self._drop(key, ['invariant'], problem.message)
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
                return self._drop(key, ['panics', 'ensures'], problem.message)
            # Such as a `cfg`, which only an `.rs` file can use.
            self.plain.add(file.name)
            self.report.notes.append(f'Rattle can\'t say which functions in {file.name} never panic: {problem.message} (line {problem.line}).')
            return None
        if function is None:
            at = max((t for t in file.types if t <= offset or file.line(t) <= file.line(offset) + 3), default=None)
            if at is None or (file.name, at) in self.partial:
                return f'{problem.message} ({file.name}, line {problem.line})'
            self.partial.add((file.name, at))
            return None
        for goal in problem.goals:
            if goal.name.endswith('-allowed'):
                self.open.add(key)
                self._drop(key, ['panics'], None)
                self._explain(key, Reason(goal.line, explain.panic(goal, self._callee), goal.text))
            else:
                kind = 'invariant' if goal.name.startswith('loop-') else 'ensures'
                rules = [r for r in self.rules[key] if r.kind == kind and (key, r) not in self.dropped]
                if not rules:
                    if any(r.kind == kind for r in self.rules[key]):
                        continue
                    return f'{problem.message} ({file.name}, line {problem.line})'
                self._drop(key, [kind], explain.rule(goal))
        return None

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
            elif proved and key[0] not in self.plain:
                verdict.panics = 'only when its rule says' if limited else 'never'
            for rule, shown in zip(self.rules[key], verdict.rules):
                if (key, rule) in self.dropped:
                    shown.proved = 'no'
                elif proved and key[0] not in self.plain:
                    shown.proved = 'yes'
            verdict.reasons.sort(key=lambda r: r.line)
