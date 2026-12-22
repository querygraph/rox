import unittest

from rox.rules import read, structs
from rox.source import functions


def clauses(code):
    found = functions(code)
    rules, wrong = read(code, found, structs({'a': code}))
    return [r.clause for f in found for r in rules[f]] + [message for _, message in wrong]


class Rules(unittest.TestCase):
    def one(self, rule, signature='a: usize, b: usize', returns='bool'):
        code = f'struct P {{ x: u32, pub y: i32 }}\n//@ {rule}\n#[inline]\npub fn f({signature}) -> {returns} {{}}'
        found = clauses(code)
        self.assertEqual(len(found), 1, found)
        return found[0]

    def test_precedence(self):
        self.assertEqual(self.one('panics only when a + b * 2 < 9 || a == 1 && !(b != 2)'),
                         '(((a + (b * 2)) < 9) ⊎ ((a ≡ 1) × (¬ (b ≢ 2))))')
        self.assertEqual(self.one('panics only when a > b'), '(b < a)')
        self.assertEqual(self.one('ensures a == 1 ==> b == 2 ==> result'), '((a ≡ 1) → ((b ≡ 2) → (result ≡ true)))')

    def test_references(self):
        self.assertEqual(self.one('panics only when p.x == 0', "p: &'a P"), '(p.now.x ≡ 0)')
        self.assertEqual(self.one('panics only when p.x == 0', 'p: &mut P'), '(p.old.x ≡ 0)')
        self.assertEqual(self.one('ensures new(p).x == old(p).x + 1', 'p: &mut P'), '(p.new.x ≡ (p.old.x + 1))')
        self.assertEqual(self.one('panics only when i >= v.len()', 'v: &[u8], i: usize'), '((length v.now) ≤ i)')

    def test_signed(self):
        self.assertEqual(self.one('panics only when p.y <= -1', 'p: P'), '(p.y ≤ℤ ((pos 0) -ℤ (pos 1)))')
        self.assertEqual(self.one('ensures result == a - 1', 'a: i32', 'i32'), '(result ≡ (a -ℤ (pos 1)))')

    def test_what_we_refuse(self):
        for rule, signature in [('panics only when a - b == 0', 'a: u8, b: u8'), ('panics only when a < b', 'a: u8, b: i8'),
                                ('panics only when a / b == 0', 'a: u8, b: u8'), ('panics only when a', 'a: u8'),
                                ('panics only when a.z == 1', 'a: P'), ('panics only when c == 1', 'a: u8'),
                                ('ensures a == 1', 'a: &mut u8'), ('panics only when a == 1 }', 'a: u8'),
                                ('panics only when a < 1.5', 'a: f64'), ('always a', 'a: u8')]:
            found = self.one(rule, signature)
            self.assertNotRegex(found, '[≡≤<ℤ]', rule)

    def test_invariant(self):
        code = '''fn f(v: &[u8]) {
            let mut i = 0;
            //@ invariant i <= v.len()
            while i < v.len() { i += 1; }
        }'''
        self.assertEqual(clauses(code), ['(now.i ≤ (length now.v.now))'])

    def test_text(self):
        self.assertEqual(clauses('fn f() { let _ = "\n//@ ensures\n"; }'), [])


if __name__ == '__main__':
    unittest.main()
