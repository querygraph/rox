import unittest

from rox.source import Copy, closure_marks, functions, without_tests


class Source(unittest.TestCase):
    def names(self, text):
        return [f.name for f in functions(text)]

    def test_names(self):
        text = '''
        fn a() {} mod m { impl<T: Fn(u8) -> u8> Tr<T> for S<T> where T: Copy { fn b(&self) { fn c() {} } } }
        trait T { fn none(&self); fn d() {} } impl fmt::Display for &P { fn e() {} }
        '''
        self.assertEqual(self.names(text), ['a', 'm::S::b', 'm::S::b::c', 'T::d', 'P::e'])

    def test_text_is_not_code(self):
        text = r'''
        // fn no() {}
        /* fn no() { /* } */ fn no() {} */
        fn a<'a>(x: &'a str) -> char { let _ = r#"fn no() { ""#; let _ = "\"fn no() {"; '{' }
        macro_rules! m { () => { fn no() {} } }
        fn b(f: fn(u8) -> u8) { let _ = b'\''; }
        '''
        self.assertEqual(self.names(text), ['a', 'b'])

    def test_generic(self):
        found = functions("fn a<'a>(x: &'a u8) {} fn b<T>(x: T) {} fn c<const N: usize>() {} fn d(x: impl Copy) {} impl<T> S<T> { fn e() {} }")
        self.assertEqual([f.generic for f in found], [False, True, False, True, True])

    def test_without_tests(self):
        text = 'fn a() {}\n#[cfg(test)]\nmod t {\n fn no() {}\n}\n#[test]\nfn no() {}\nfn b() {}\n'
        cut = without_tests(text)
        self.assertEqual(self.names(cut), ['a', 'b'])
        self.assertEqual([len(line) for line in cut.split('\n')], [len(line) for line in text.split('\n')])

    def test_closures(self):
        def marked(text):
            return Copy(text, '', closure_marks(text, text.index('|'), 'C')).text[1:]
        self.assertEqual(marked('f(|x| x * 2, 3)'), 'f(|x| C { x * 2 }, 3)')
        self.assertEqual(marked('f(|(a, b): (u8, u8)| { a })'), 'f(|(a, b): (u8, u8)| C { a })')
        self.assertEqual(marked('f(|| g(1, 2)[0]);'), 'f(|| C { g(1, 2)[0] });')
        self.assertEqual(marked('f(|x| -> u8 { x })'), 'f(|x| -> u8 C { x })')

    def test_positions(self):
        text = 'one two\nthree four'
        copy = Copy(text, 'first', [(4, 'XX '), (14, 'YY ')])
        self.assertEqual(copy.text, 'first\none XX two\nthree YY four')
        for word in ('one', 'two', 'three', 'four'):
            line = next(i for i, l in enumerate(copy.text.split('\n'), 1) if word in l)
            column = copy.text.split('\n')[line - 1].index(word) + 1
            self.assertEqual(copy.original(line, column), text.index(word))


if __name__ == '__main__':
    unittest.main()
