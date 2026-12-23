import unittest

from rox.source import Copy, functions, loops, without_tests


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

    def test_first_word(self):
        text = '#[inline] pub(crate) const unsafe fn a() {} extern "C" fn b() {} async fn c() {}'
        self.assertEqual([text[f.start:f.start + 6] for f in functions(text)], ['pub(cr', 'extern', 'async '])

    def test_rattle_names(self):
        text = 'mod m { impl<T> S<T> { fn a() {} } fn b() {} } impl D for S { fn c() {} }'
        self.assertEqual([(f.rattle, f.owner) for f in functions(text)], [('m-impl-S-a', 'S'), ('m-b', ''), ('', 'S')])

    def test_loops(self):
        text = "fn a() { while low < high { for &x in xs { } } 'scan: loop { } while let Some(y) = z { } }"
        self.assertEqual([l.name for l in loops(text, functions(text)[0])], ['loop-low', 'loop-x', 'scan', 'loop-y'])

    def test_positions(self):
        text = 'one two\nthree four'
        copy = Copy(text, [(0, '#! '), (4, 'XX '), (14, 'YY ')])
        self.assertEqual(copy.text, '#! one XX two\nthree YY four')
        for word in ('one', 'two', 'three', 'four'):
            line = next(i for i, l in enumerate(copy.text.split('\n'), 1) if word in l)
            column = copy.text.split('\n')[line - 1].index(word) + 1
            self.assertEqual(copy.original(line, column), text.index(word))


if __name__ == '__main__':
    unittest.main()
