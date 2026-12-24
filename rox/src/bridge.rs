//! A bridge gives a trait of this crate to all types that have a trait of another one: `impl<A: other::Alloc> Alloc for A`.
//! If the other trait is lost, so is the bridge. That matters only if something here can have a value of such a type.
use crate::source::{Token, tokens};
use crate::without::{Source, is};

const POINTERS: [&str; 3] = ["Box", "Rc", "Arc"];

/// The path of the trait that bounds the parameter `name`, if this impl's words from `start` to `end` have exactly one place for it. With it comes the place of its last word.
pub fn bound<'a>(items: &'a [Token], start: usize, end: usize, name: &str) -> Option<(Vec<&'a str>, usize)> {
    let mut places = (start + 1..end).filter(|&i| items[i].is(name) && items[i - 1].is_in(&["<", ",", "where"]) && is(items, i + 1, ":"));
    let (at, None) = (places.next()?, places.next()) else { return None };
    let path: Vec<&Token> = items[at + 2..end].iter().take_while(|t| t.is_word() || t.is("::")).collect();
    // `A: Alloc + Clone` gives the bridge to fewer types, which is fine, and `A: Alloc<u8>` would need a closer look.
    let next = items.get(at + 2 + path.len())?;
    let last = at + 1 + path.len();
    next.is_in(&[">", ",", "+", "{", "where"]).then(|| (path.into_iter().filter(|t| t.is_word()).map(|t| t.text.as_str()).collect(), last))
}

/// Whether `library`, with these files, gives its trait only to types of its own, to pointers to what has it, and to types that `is_said` doesn't know.
/// Files of other crates, which can follow its own, may name neither the library nor the trait.
pub fn keeps_to_itself(files: &[Source], library: &str, name: &str, is_said: &dyn Fn(&str) -> bool) -> bool {
    let Some((first, _)) = files.first() else { return false };
    let (own, others): (Vec<&Source>, Vec<&Source>) = files.iter().partition(|(of, _)| of == first);
    let own: Vec<Vec<Token>> = own.iter().map(|(_, text)| tokens(text)).collect();
    let pairs = || own.iter().flat_map(|items| items.windows(2));
    let makes = |kind: &'static [&'static str], name: &str| pairs().filter(|w| w[0].is_in(kind) && w[1].is(name)).count();
    let is_own = |of: &str| makes(&["struct", "enum", "union"], of) == 1 && makes(&["type", "as"], of) == 0;
    makes(&["trait"], name) == 1
        && others.iter().all(|(_, text)| names_neither(text, library, name))
        && own.iter().all(|items| (0..items.len()).filter(|&i| gives(items, i, name)).all(|i| is_for_its_own(items, i, name, &is_own, is_said)))
}

/// Whether a file has neither of these words.
pub fn names_neither(text: &[char], library: &str, name: &str) -> bool {
    !tokens(text).iter().any(|t| t.is(library) || t.is(name))
}

/// Whether the word at `i` is the last one before the `for` of an impl of this trait, or of one that a macro names.
fn gives(items: &[Token], i: usize, name: &str) -> bool {
    let is_generic = || items[i].is(name) && is(items, i + 1, "<") && !is_bound(items, i);
    items[i].is(name) && is(items, i + 1, "for") || is_generic() || i > 0 && items[i - 1].is("$") && is(items, i + 1, "for")
}

fn is_bound(items: &[Token], i: usize) -> bool {
    let start = (0..i).rev().find(|&j| !items[j].is_word() && !items[j].is("::"));
    start.is_some_and(|j| items[j].is_in(&[":", "+"]))
}

fn is_for_its_own(items: &[Token], i: usize, name: &str, is_own: &dyn Fn(&str) -> bool, is_said: &dyn Fn(&str) -> bool) -> bool {
    if !items[i].is(name) || !is(items, i + 1, "for") {
        return false;
    }
    let Some(start) = (0..i).rev().find(|&j| items[j].is("impl")) else { return false };
    let Some(end) = (i..items.len()).find(|&j| items[j].is_in(&["{", ";"])) else { return false };
    let has_it = |of: &Token| bound(items, start, end, &of.text).is_some_and(|(path, _)| path.last() == Some(&name));
    let is_generic = |of: &Token| (start + 1..i).any(|j| items[j].is(&of.text) && items[j - 1].is_in(&["<", ",", "const"]));
    let mut at = i + 2;
    while at < end && (items[at].is_in(&["&", "mut"]) || items[at].text.starts_with('\'')) {
        at += 1;
    }
    // The last word of its path, as in `module::Type<T>`.
    while at + 2 < end && items[at].is_word() && items[at + 1].is("::") {
        at += 2;
    }
    let of = &items[at];
    if !of.is_word() {
        return false;
    }
    if is_generic(of) {
        return has_it(of);
    }
    if of.is_in(&POINTERS) && is(items, at + 1, "<") && is_in_brackets(items, at + 2) {
        return has_it(&items[at + 2]);
    }
    is_own(&of.text) || of.text.starts_with(char::is_uppercase) && !is(items, at + 1, "<") && !is_said(&of.text)
}

/// Whether the word at `i` is all that these brackets have.
fn is_in_brackets(items: &[Token], i: usize) -> bool {
    items.get(i).is_some_and(Token::is_word) && is(items, i + 1, ">")
}
