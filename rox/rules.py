"""Rules that an author writes in comments, which rustc ignores.

    //@ panics only when high < low
    //@ ensures result <= 100
    //@ invariant low <= high            (above a loop)
    //@ decreases high - low             (above a loop, to prove that it ends)

An expression looks like Rust, but its numbers are exact, so nothing in it overflows. We translate it into
AnTT by its types, and refuse what we can't translate exactly.
"""

from dataclasses import dataclass
import hashlib
import json
import re

from .source import closing, loops, tokens

RULE = re.compile(r'^[ \t]*//@[ \t]*(.*?)[ \t\r]*$', re.M)
UNSIGNED = {'u8': 8, 'u16': 16, 'u32': 32, 'u64': 64, 'u128': 128, 'usize': 64}
SIGNED = {'i8': 8, 'i16': 16, 'i32': 32, 'i64': 64, 'i128': 128, 'isize': 64}
COMPARISONS = {'<': ('<', False), '<=': ('≤', False), '>': ('<', True), '>=': ('≤', True)}


class Unreadable(Exception):
    pass


@dataclass(frozen=True)
class Rule:
    kind: str  # panics, ensures, invariant or decreases
    text: str  # as the author wrote it
    line: int
    clause: str  # in AnTT
    loop: str = ''


@dataclass(frozen=True)
class Value:
    text: str
    type: str  # nat, int, prop, or a Rust type


@dataclass(frozen=True)
class Scope:
    """What a name means in a rule. `kind` is the rule's."""
    kind: str
    parameters: dict
    returns: str
    structs: dict
    locals: dict


def structs(files):
    """The fields of each struct that has names for them."""
    found = {}
    for text in files.values():
        items = tokens(text)
        for i, token in enumerate(items):
            if token.text != 'struct' or token.kind != 'word':
                continue
            j = i + 2
            while j < len(items) and items[j].text not in ('{', ';', '('):
                j += 1
            if j < len(items) and items[j].text == '{':
                fields = dict(_named(items[j + 1:closing(items, j)]))
                # Two structs of one name would make a field's type a guess.
                found[items[i + 1].text] = {} if items[i + 1].text in found else fields
    return found


def _named(items):
    """The names and types in `a: T, b: U`, with any attributes and `pub` left out."""
    part, depth, i = [], 0, 0
    parts = [part]
    while i < len(items):
        text = items[i].text
        if text == '#' and depth == 0:
            i = closing(items, i + 1) + 1
            continue
        depth += (text in '([{<') - (text in ')]}>')
        if text == ',' and depth == 0:
            part = []
            parts.append(part)
        else:
            part.append(items[i])
        i += 1
    for part in parts:
        words = [t.text for t in part]
        if ':' in words:
            at = words.index(':')
            yield words[at - 1], _type(words[at + 1:])


def _type(words):
    """A type's words, without lifetimes, as `&mut Vec < u32 >`."""
    text = ' '.join(word for word in words if not word.startswith("'"))
    return re.sub(r'\s+', ' ', text).replace('& mut ', '&mut ').replace('& ', '&').strip()


def _signature(text, function):
    items = [t for t in tokens(text) if function.start <= t.start < function.body]
    at = next(i for i, t in enumerate(items) if t.text == 'fn') + 2
    if items[at].text == '<':
        depth = 0
        while True:
            depth += (items[at].text == '<') - (items[at].text == '>')
            at += 1
            if not depth:
                break
    end = closing(items, at)
    parameters = dict(_named(items[at + 1:end]))
    receiver = ''.join(t.text for t in items[at + 1:end] if t.kind != 'lifetime').split(',')[0]
    if receiver in ('self', 'mutself', '&self', '&mutself'):
        parameters['self'] = {'&': '&', 'm': ''}.get(receiver[0], '') + ('mut ' if receiver == '&mutself' else '') + function.owner
    rest = [t.text for t in items[end + 1:]]
    returns = '()'
    if rest and rest[0] == '->':
        rest = rest[1:rest.index('where')] if 'where' in rest else rest[1:]
        returns = _type(rest)
    own = lambda type: re.sub(r'\bSelf\b', function.owner, type)
    return {name: own(type) for name, type in parameters.items()}, own(returns)


def _locals(text, function):
    """The types that the body states for its variables."""
    found = {}
    for match in re.finditer(r'\blet\s+(?:mut\s+)?(\w+)\s*:\s*([^=;]+)[=;]', text[function.body:function.end]):
        found[match[1]] = _type([t.text for t in tokens(match[2])])
    return found


def read(text, found, fields):
    """The rules of each function in a file, and the comments that Rox can't read, as (line, message)."""
    rules, wrong = {f: [] for f in found}, []
    code = tokens(text)
    for match in RULE.finditer(text):
        if any(t.start <= match.start() < t.end for t in code):
            continue  # inside a string
        line = text.count('\n', 0, match.start()) + 1
        body = match[1]
        try:
            following = _next(code, match.end())
            if (m := re.fullmatch(r'panics\s+only\s+when\s+(.+)', body)) or (m := re.fullmatch(r'ensures\s+(.+)', body)):
                kind = 'panics' if body.startswith('panics') else 'ensures'
                function = next((f for f in found if f.start == following), None)
                if function is None:
                    raise Unreadable('there is no function right below this rule')
                if not function.rattle and function.owner:
                    raise Unreadable('Rattle takes no rule on a trait\'s method')
                parameters, returns = _signature(text, function)
                scope = Scope(kind, parameters, returns, fields, {})
                rules[function].append(Rule(kind, body, line, proposition(m[1], scope)))
            elif m := re.fullmatch(r'(?:invariant|decreases)\s+(.+)', body):
                kind = body.split()[0]
                function, loop = next(((f, l) for f in found for l in loops(text, f) if l.start == following), (None, None))
                if loop is None:
                    raise Unreadable('there is no loop right below this rule')
                if not loop.name:
                    raise Unreadable('give this loop a label, as in `\'search: loop`, so that Rox can name it')
                if not function.rattle:
                    raise Unreadable('Rox can\'t name this function for Rattle')
                parameters, returns = _signature(text, function)
                scope = Scope(kind, parameters, returns, fields, _locals(text, function))
                rules[function].append(Rule(kind, body, line, (proposition if kind == 'invariant' else measure)(m[1], scope), loop.name))
            else:
                raise Unreadable('a rule starts with `panics only when`, `ensures`, `invariant` or `decreases`')
        except Unreadable as error:
            wrong.append((line, str(error)))
    return rules, wrong


def promise(text, function, rules, fields):
    """What a person reads before relying on a function's rules, or None if it has none that a caller sees.

    It has the signature, the rules and the fields of each struct that they lead to. The digest changes if any does.
    """
    seen = [rule.text for rule in rules if rule.kind in ('panics', 'ensures')]
    if not seen:
        return None
    signature = [t.text for t in tokens(text) if function.start <= t.start < function.body]
    types, waiting = {}, [function.owner, *signature]
    while waiting:
        name = waiting.pop()
        if name in fields and name not in types:
            types[name] = fields[name]
            waiting += [t.text for type in fields[name].values() for t in tokens(type)]
    found = {'function': function.name, 'signature': ' '.join(signature), 'rules': seen, 'types': dict(sorted(types.items()))}
    return found | {'digest': hashlib.sha256(json.dumps(found, sort_keys=True).encode()).hexdigest()}


def _next(code, at):
    """The offset of the first code after `at` that isn't an attribute."""
    i = next((i for i, t in enumerate(code) if t.start >= at), len(code))
    while i + 1 < len(code) and code[i].text == '#':
        i = closing(code, i + 1) + 1
    return code[i].start if i < len(code) else -1


WORDS = re.compile(r'\s*(?:(\d[\d_]*)(?:[ui](?:8|16|32|64|128|size))?\b|(\w+)|(==>|==|!=|<=|>=|&&|\|\||::|[-+*/%<>!().]))')


def measure(text, scope):
    """A number that falls on each turn of a loop, in AnTT. Its subtraction stops at zero."""
    return _read(text, scope, _Reader.number)


def likely_measure(loop, text, function, fields):
    """What falls on each turn, going by a `while`'s condition, or None. Rattle has to prove it, so a bad guess claims nothing."""
    parameters, returns = _signature(text, function)
    scope = Scope('decreases', parameters, returns, fields, _locals(text, function))
    for part in loop.condition.split('&&'):
        match = re.fullmatch(r'\s*([^<>=!|]+?)\s*(<=|>=|<|>|!=)\s*([^<>=!|]+?)\s*', part)
        if not match:
            continue
        left, sign, right = match.groups()
        guess = {'<': f'{right} - {left}', '<=': f'{right} + 1 - {left}', '>': f'{left} - {right}', '>=': f'{left} + 1 - {right}', '!=': left}[sign]
        try:
            return measure(guess, scope)
        except Unreadable:
            continue
    return None


def proposition(text, scope):
    """A rule's expression, in AnTT."""
    return _read(text, scope, _Reader.prop)


def _read(text, scope, as_kind):
    items, at = [], 0
    while text[at:].strip():
        match = WORDS.match(text, at)
        if not match:
            raise Unreadable(f'Rox can\'t read `{text[at:].strip()}`')
        items.append(match[1].replace('_', '') if match[1] else match[2] or match[3])
        at = match.end()
    reader = _Reader(items, scope)
    value = as_kind(reader, reader.implication())
    if reader.items:
        raise Unreadable(f'Rox doesn\'t expect `{reader.items[0]}` there')
    return value


class _Reader:
    def __init__(self, items, scope):
        self.items, self.scope = items, scope

    def take(self, *wanted):
        if self.items and self.items[0] in wanted:
            return self.items.pop(0)
        return None

    def expect(self, wanted):
        if not self.take(wanted):
            raise Unreadable(f'`{wanted}` is missing')

    def prop(self, value):
        if value.type == 'prop':
            return value.text
        if value.type == 'bool':
            return f'({value.text} ≡ true)'
        raise Unreadable('this is a value, and a rule needs a condition')

    def number(self, value):
        if value.type in ('nat', 'literal'):
            return value.text
        raise Unreadable('`decreases` needs an unsigned number')

    def implication(self):
        left = self.either()
        if self.take('==>'):
            return Value(f'({self.prop(left)} → {self.prop(self.implication())})', 'prop')
        return left

    def either(self):
        left = self.both()
        while self.take('||'):
            left = Value(f'({self.prop(left)} ⊎ {self.prop(self.both())})', 'prop')
        return left

    def both(self):
        left = self.comparison()
        while self.take('&&'):
            left = Value(f'({self.prop(left)} × {self.prop(self.comparison())})', 'prop')
        return left

    def comparison(self):
        left = self.sum()
        sign = self.take('==', '!=', '<', '<=', '>', '>=')
        if not sign:
            return left
        right = self.sum()
        if self.items and self.items[0] in ('==', '!=', '<', '<=', '>', '>='):
            raise Unreadable('join two comparisons with `&&`')
        if left.type in ('prop', 'bool') and right.type in ('prop', 'bool') and sign in ('==', '!='):
            same = f'({self.prop(left)} ↔ {self.prop(right)})'
            return Value(same if sign == '==' else f'(¬ {same})', 'prop')
        left, right = self.numbers(left, right)
        if sign in ('==', '!='):
            return Value(f'({left.text} {"≡" if sign == "==" else "≢"} {right.text})', 'prop')
        symbol, swap = COMPARISONS[sign]
        if swap:
            left, right = right, left
        return Value(f'({left.text} {symbol}{"ℤ" if left.type == "int" else ""} {right.text})', 'prop')

    def numbers(self, *values):
        """Bring numbers to one type. Only a literal can change its own."""
        types = {v.type for v in values}
        if types == {'int', 'literal'}:
            return [Value(f'(pos {v.text})', 'int') if v.type == 'literal' else v for v in values]
        if types <= {'nat', 'literal'}:
            return [Value(v.text, 'nat') for v in values]
        if types == {'int'}:
            return list(values)
        if types == {'int', 'nat'}:
            raise Unreadable('this mixes signed and unsigned numbers')
        raise Unreadable('Rox can only compare and add numbers here')

    def sum(self):
        left = self.product()
        while sign := self.take('+', '-'):
            left, right = self.numbers(left, self.product())
            if sign == '-' and left.type != 'int' and self.scope.kind != 'decreases':
                raise Unreadable('an unsigned subtraction could go below zero, so move that part to the other side as an addition')
            left = Value(f'({left.text} {sign}{"ℤ" if left.type == "int" else ""} {right.text})', left.type)
        return left

    def product(self):
        left = self.unary()
        while sign := self.take('*', '/', '%'):
            right = self.unary()
            if sign == '*':
                left, right = self.numbers(left, right)
                left = Value(f'({left.text} *{"ℤ" if left.type == "int" else ""} {right.text})', left.type)
            elif left.type in ('nat', 'literal') and right.type == 'literal' and int(right.text):
                left = Value(f'({left.text} {sign} {right.text})', 'nat')
            else:
                raise Unreadable('Rox can only divide an unsigned number by a number that you write out')
        return left

    def unary(self):
        if self.take('!'):
            return Value(f'(¬ {self.prop(self.unary())})', 'prop')
        if self.take('-'):
            value = self.unary()
            if value.type not in ('int', 'literal'):
                raise Unreadable('an unsigned number has no negative')
            text = value.text if value.type == 'int' else f'(pos {value.text})'
            return Value(f'((pos 0) -ℤ {text})', 'int')
        return self.path()

    def path(self):
        if self.take('('):
            value = self.implication()
            self.expect(')')
        elif not self.items:
            raise Unreadable('the rule ends too early')
        else:
            value = self.atom(self.items.pop(0))
        while self.take('.'):
            name = self.items.pop(0) if self.items else ''
            if name == 'len' and self.take('('):
                self.expect(')')
                if not re.match(r'(\[|Vec\b|str$|String$)', value.type):
                    raise Unreadable('Rox knows `.len()` only for a slice, an array, a `Vec` or text')
                value = Value(f'(length {value.text})', 'nat')
            else:
                fields = self.scope.structs.get(value.type)
                if not fields or name not in fields:
                    raise Unreadable(f'Rox doesn\'t know the field `{name}` of `{value.type}`')
                value = self.typed(f'{value.text}.{name}', fields[name], '')
        return value

    def atom(self, word):
        if word.isdigit():
            return Value(word, 'literal')
        if word in ('true', 'false'):
            return Value(word, 'bool')
        if word in ('old', 'new') and self.take('('):
            name = self.items.pop(0) if self.items else ''
            type = self.scope.parameters.get(name, '')
            if not type.startswith('&mut '):
                raise Unreadable(f'`{word}` needs a parameter that is a `&mut`')
            if self.scope.kind != 'ensures':
                raise Unreadable(f'`{word}` belongs in `ensures`')
            self.expect(')')
            return self.typed(f'{name}.{word}', type[5:], '')
        if word in UNSIGNED or word in SIGNED:
            self.expect('::')
            limit = self.items.pop(0) if self.items else ''
            if word in UNSIGNED and limit == 'MAX':
                return Value(f'({2 ** UNSIGNED[word] - 1})', 'nat')
            if word in SIGNED and limit in ('MAX', 'MIN'):
                top = 2 ** (SIGNED[word] - 1)
                return Value(f'(pos {top - 1})' if limit == 'MAX' else f'((pos 0) -ℤ (pos {top}))', 'int')
            raise Unreadable(f'Rox doesn\'t know `{word}::{limit}`')
        if word == 'result' and self.scope.kind == 'ensures' and word not in self.scope.parameters:
            return self.typed('result', self.scope.returns, '')
        if self.scope.kind in ('invariant', 'decreases'):
            # A variable may hide a parameter of its name, and we can't see that.
            type = self.scope.locals.get(word) or self.scope.parameters.get(word) or 'usize'
            return self.typed(f'now.{word}', type, 'old')
        if word not in self.scope.parameters:
            raise Unreadable(f'`{word}` isn\'t a parameter')
        type = self.scope.parameters[word]
        if type.startswith('&mut ') and self.scope.kind == 'ensures':
            raise Unreadable(f'say `old({word})` or `new({word})`')
        return self.typed(word, type, 'old')

    def typed(self, text, type, changing):
        """A value of a Rust type, seen through its references. A measure already sees what they point to."""
        if self.scope.kind == 'decreases':
            return Value(text, _number(type.replace('&mut ', '').replace('&', '')))
        while type.startswith('&'):
            if type.startswith('&mut '):
                if not changing:
                    raise Unreadable('Rox can\'t follow a `&mut` there')
                text, type = f'{text}.{changing}', type[5:]
            else:
                text, type = f'{text}.now', type[1:]
        return Value(text, _number(type))


def _number(type):
    return 'nat' if type in UNSIGNED else 'int' if type in SIGNED else type
