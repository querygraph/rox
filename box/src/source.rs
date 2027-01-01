//! What Box reads from Blood source itself.
//!
//! Blood names each function and gives the place of each check in it, but no place for the function. So Box finds each
//! function in its file. This judges no code. It only has to see where a function begins and ends, and for that it has to
//! know what is a comment and what is inside a string, and no more of the language.
//!
//! It also reads half-written code, since an editor asks while a person types. So nothing here fails: what it can't make
//! out, it leaves out.

/// What a piece of code is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// A name, a keyword or a number.
    Word,
    /// A string or character literal, whole.
    Text,
    /// Any other character, and `->` and `=>` as one piece.
    Mark,
}

#[derive(Clone, Copy, Debug)]
struct Token<'a> {
    kind: Kind,
    text: &'a str,
    /// Where it begins, in bytes.
    at: usize,
}

impl Token<'_> {
    fn end(&self) -> usize {
        self.at + self.text.len()
    }

    /// Whether it is this word or mark, and not a string that reads the same.
    fn is(&self, text: &str) -> bool {
        self.kind != Kind::Text && self.text == text
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The length of the raw string that this begins with, as in `r#"a "b" c"#`, if it begins with one. `r#name` is a name.
fn raw_string(rest: &str) -> Option<usize> {
    let after = rest.strip_prefix('r')?;
    let hashes = after.len() - after.trim_start_matches('#').len();
    let inside = after[hashes..].strip_prefix('"')?;
    let close = format!("\"{}", "#".repeat(hashes));
    let start = 1 + hashes + 1;
    Some(inside.find(&close).map_or(rest.len(), |at| start + at + close.len()))
}

/// Keep punctuation inside a character out of the surrounding code. Look for
/// one scalar or one escape and an immediate closing quote, never across lines.
fn character(rest: &str) -> Option<usize> {
    let mut chars = rest.strip_prefix('\'')?.chars();
    let value = match chars.next()? {
        '\\' => chars.next()?,
        '\'' => return None,
        c => c,
    };
    if matches!(value, '\r' | '\n') {
        return None;
    }
    let tail = chars.as_str().strip_prefix('\'')?;
    Some(rest.len() - tail.len())
}

/// The length of the string that this begins with. In a string, `${` begins code that runs to its `}`, and that code can
/// have strings of its own. `$$` is a dollar.
fn string(rest: &str) -> usize {
    let mut at = 1;
    while let Some(c) = rest[at..].chars().next() {
        let next = rest[at + c.len_utf8()..].chars().next();
        match (c, next) {
            ('"', _) => return at + 1,
            ('\\', Some(escaped)) => at += 1 + escaped.len_utf8(),
            ('$', Some('$')) => at += 2,
            ('$', Some('{')) => at = code_end(rest, at + 2),
            _ => at += c.len_utf8(),
        }
    }
    rest.len()
}

/// Where the code inside a string ends: after the `}` that closes it. It began after `${`.
fn code_end(source: &str, mut at: usize) -> usize {
    let mut depth = 1;
    // Whether the character before was part of a word. An `r` at the end of a name begins no raw string.
    let mut in_word = false;
    while let Some(c) = source[at..].chars().next() {
        let rest = &source[at..];
        if let Some(length) = character(rest).or_else(|| raw_string(rest).filter(|_| !in_word)) {
            at += length;
        } else if c == '"' {
            at += string(rest);
        } else {
            depth += usize::from(c == '{');
            depth -= usize::from(c == '}');
            at += c.len_utf8();
            if depth == 0 {
                break;
            }
        }
        in_word = is_word(c);
    }
    at
}

/// The line that a byte is in, counted from 1.
pub fn line_at(source: &str, byte: usize) -> u64 {
    1 + source.as_bytes()[..byte.min(source.len())].iter().filter(|&&b| b == b'\n').count() as u64
}

/// The source with spaces where its comments are, so that every place stays where it is.
pub fn blanked(source: &str) -> String {
    blank_of(source, &tokens(source))
}

fn blank_of(source: &str, all: &[Token]) -> String {
    let mut blank: Vec<u8> = source.bytes().map(|b| if b == b'\n' { b } else { b' ' }).collect();
    for token in all {
        blank[token.at..token.end()].copy_from_slice(token.text.as_bytes());
    }
    // Only whole pieces of the text were put back, and all else is a space or a line end.
    String::from_utf8(blank).unwrap_or_default()
}

/// The pieces of some Blood code, without its comments. Blood has `//` comments only.
fn tokens(source: &str) -> Vec<Token<'_>> {
    let mut found: Vec<Token> = vec![];
    let mut at = 0;
    while let Some(first) = source[at..].chars().next() {
        let rest = &source[at..];
        // A word takes all its letters, so an `r` here doesn't end a longer name.
        let (kind, length) = if first.is_whitespace() {
            at += first.len_utf8();
            continue;
        } else if rest.starts_with("//") {
            at += rest.find('\n').unwrap_or(rest.len());
            continue;
        } else if let Some(length) = character(rest).or_else(|| raw_string(rest)) {
            (Kind::Text, length)
        } else if first == '"' {
            (Kind::Text, string(rest))
        } else if is_word(first) {
            let length = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            // `r#region` is the name `region`, written so because `region` is a word of Blood.
            let named = rest[length..].strip_prefix('#').filter(|_| &rest[..length] == "r").map(|name| name.find(|c| !is_word(c)).unwrap_or(name.len()));
            (Kind::Word, length + named.filter(|more| *more > 0).map_or(0, |more| 1 + more))
        } else if rest.starts_with("->") || rest.starts_with("=>") {
            (Kind::Mark, 2)
        } else {
            (Kind::Mark, first.len_utf8())
        };
        found.push(Token { kind, text: &rest[..length], at });
        at += length;
    }
    found
}

/// The piece after the one that closes the bracket at `open`, of whatever kind the brackets inside are. None if nothing closes it.
fn closed(all: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, token) in all.iter().enumerate().skip(open) {
        if ["(", "[", "{"].iter().any(|mark| token.is(mark)) {
            depth += 1;
        } else if [")", "]", "}"].iter().any(|mark| token.is(mark)) {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i + 1);
            }
        }
    }
    None
}

/// The piece after the `>` that closes the type parameters at `open`.
fn after_parameters(all: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, token) in all.iter().enumerate().skip(open) {
        depth += usize::from(token.is("<"));
        if token.is(">") {
            depth = depth.saturating_sub(1);
            if depth == 0 {
                return Some(i + 1);
            }
        }
    }
    None
}

/// A precondition or postcondition in a function head, in bytes. The condition follows the keyword.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContractClause {
    pub keyword: std::ops::Range<usize>,
    pub end: usize,
}

/// A function as its file declares it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Declared {
    /// The name after `fn`, such as `count` or `Line.total`.
    pub name: String,
    /// The namespace that it is declared in. Empty before a file's first `namespace`.
    pub namespace: String,
    /// The line of its `fn`, counted from 1.
    pub line: u64,
    /// From its `pub`, `priv` or `fn` to the end of its body, in bytes.
    pub bytes: (usize, usize),
    /// Where its name is, in bytes.
    pub name_bytes: (usize, usize),
    /// Where its head ends, in bytes: at the `{` of its body, or where it ends if it has none.
    pub head_end: usize,
    /// Its `requires` and `ensures` in source order, excluding words inside types, comments and strings.
    pub clauses: Vec<ContractClause>,
    /// Written service requirements on the function itself.
    pub needs: Vec<String>,
    /// `pub`, `priv`, or nothing if it says neither.
    pub visibility: String,
    /// Whether it has type parameters.
    pub is_generic: bool,
    /// Whether it has a body. A function that a trait only asks for has none.
    pub has_body: bool,
    /// What it is inside of, if it isn't at the top of its file.
    pub inside: Option<Holder>,
}

/// Something that holds functions, such as `impl Show for Line`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Holder {
    /// The word that opens it: `impl`, `trait`, `service`, `layer` or `bundle`.
    pub kind: String,
    /// What stands between that word and its `{`, with one space between all words: `Show for Line`.
    pub head: String,
}

impl Holder {
    /// What its functions belong to: the type of an `impl`, and the name of anything else.
    pub fn owner(&self) -> &str {
        if self.kind == "impl" {
            return self.head.rsplit_once(" for ").map_or(&self.head, |(_, owner)| owner);
        }
        self.head.split(|c: char| [':', '<', '('].contains(&c) || c.is_whitespace()).next().unwrap_or("")
    }

    /// The trait that an `impl` is of, if it is of one: `Show` in `impl Show for Line`. A registry puts it into the name of a
    /// function only where two functions would have one name without it.
    pub fn of(&self) -> &str {
        self.head.rsplit_once(" for ").filter(|_| self.kind == "impl").map_or("", |(of, _)| of)
    }

    /// It in words, as the file has it but for its white space: `impl<T> Show for List<T>`.
    pub fn words(&self) -> String {
        let between = if self.head.is_empty() || self.head.starts_with('<') { "" } else { " " };
        format!("{}{between}{}", self.kind, self.head)
    }
}

impl Declared {
    /// The name of the function in a report: its namespace, what it is inside of if anything, and its own name. For a function
    /// at the top of a file, that is the name that Blood has for it. For one inside something, it is the name that a registry gives it.
    pub fn full(&self) -> String {
        let owner = self.inside.as_ref().map_or("", Holder::owner);
        [self.namespace.as_str(), owner, self.name.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(".")
    }

    /// The same with the trait that it is of before its own name, as in `shop.Row.Heavy.weight`.
    pub fn with_trait(&self) -> String {
        let (owner, of) = self.inside.as_ref().map_or(("", ""), |holder| (holder.owner(), holder.of()));
        [self.namespace.as_str(), owner, of, self.name.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(".")
    }

    /// The name to show a person who has the file open: what it is inside of, if anything, and its own name.
    pub fn shown(&self) -> String {
        let owner = self.inside.as_ref().map_or("", Holder::owner);
        [owner, self.name.as_str()].into_iter().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(".")
    }

    /// The last part of its name.
    pub fn last(&self) -> &str {
        self.name.rsplit('.').next().unwrap_or(&self.name)
    }
}

/// The words that come between a function's parameters and its body. All but `requires` have braces, or one name.
const CLAUSES: [&str; 5] = ["requires", "ensures", "needs", "fails", "from"];
/// The words that open something that holds functions.
const HOLDERS: [&str; 5] = ["impl", "trait", "service", "layer", "bundle"];
/// The words that begin something else than the rest of a function's first lines.
const STARTS: [&str; 14] = ["fn", "pub", "priv", "test", "namespace", "struct", "enum", "type", "const", "extern", "impl", "trait", "service", "layer"];

/// Normalize gaps between tokens. A string, including any spaces inside it, is a single token.
pub(crate) fn words(text: &str) -> String {
    let mut result = String::new();
    let mut end = 0;
    for token in tokens(text) {
        if end > 0 && end < token.at {
            result.push(' ');
        }
        result.push_str(token.text);
        end = token.end();
    }
    result
}

/// Whether the piece `at` is one of these words of Blood, and not a part of a name with dots that reads the same.
fn is_keyword(all: &[Token], at: usize, among: &[&str]) -> bool {
    let dot = |i: Option<usize>| i.and_then(|i| all.get(i)).is_some_and(|token| token.is("."));
    all[at].kind == Kind::Word && among.contains(&all[at].text) && !dot(at.checked_sub(1)) && !dot(Some(at + 1))
}

/// A name with dots that begins at `at`, and the piece after it.
fn dotted(all: &[Token], at: usize) -> Option<(usize, usize)> {
    all.get(at).filter(|token| token.kind == Kind::Word)?;
    let mut last = at;
    while all.get(last + 1).is_some_and(|token| token.is(".")) && all.get(last + 2).is_some_and(|token| token.kind == Kind::Word) {
        last += 2;
    }
    Some((last, last + 1))
}

/// The function whose `fn` is the piece `at`, and the piece after it. None if that `fn` declares nothing, as in the type `fn(T) -> R`.
fn function(source: &str, all: &[Token], at: usize, namespace: &str, inside: Option<&Holder>) -> Option<(Declared, usize)> {
    let (last, mut i) = dotted(all, at + 1)?;
    let name_bytes = (all[at + 1].at, all[last].end());
    let is_generic = all.get(i).is_some_and(|token| token.is("<"));
    if is_generic {
        i = after_parameters(all, i)?;
    }
    all.get(i).filter(|token| token.is("("))?;
    i = closed(all, i)?;
    // What it returns and its clauses, up to the body. The braces of a clause follow its word at once, so any other `{` is the body.
    let mut body = None;
    let mut clauses = Vec::new();
    let mut needs = Vec::new();
    let mut requires = None;
    while let Some(token) = all.get(i) {
        let is_type = token.is("fn") && all.get(i + 1).is_some_and(|next| next.is("("));
        let clause = is_keyword(all, i, &CLAUSES);
        // An unbraced precondition ends at the next clause or the body.
        if (clause || token.is("{"))
            && let Some(keyword) = requires.take()
        {
            clauses.push(ContractClause { keyword, end: token.at });
        }
        if clause && token.is("requires") {
            requires = Some(token.at..token.end());
            i += 1;
        } else if clause && all.get(i + 1).is_some_and(|next| next.is("{")) {
            i = closed(all, i + 1)?;
            if token.is("ensures") {
                clauses.push(ContractClause { keyword: token.at..token.end(), end: all[i - 1].end() });
            } else if token.is("needs") {
                needs.push(words(&blanked(&source[token.at..all[i - 1].end()])));
            }
        } else if token.is("{") {
            body = Some(i);
            break;
        } else if token.is("(") || token.is("[") {
            i = closed(all, i)?;
        } else if token.is("}") || token.is("@") || (is_keyword(all, i, &STARTS) && !is_type) {
            break;
        } else {
            i += 1;
        }
    }
    let before = at.checked_sub(1).map(|i| all[i]).filter(|token| token.is("pub") || token.is("priv"));
    // A body that nothing closes runs to the end, as it does for whoever is still writing it.
    let (end, next) = match body {
        Some(open) => closed(all, open).map_or((source.len(), all.len()), |next| (all[next - 1].end(), next)),
        None => (all[i - 1].end(), i),
    };
    let found = Declared {
        name: source[name_bytes.0..name_bytes.1].split_whitespace().collect(),
        namespace: namespace.to_string(),
        line: line_at(source, all[at].at),
        bytes: (before.map_or(all[at].at, |token| token.at), end),
        name_bytes,
        head_end: body.map_or(end, |open| all[open].at),
        clauses,
        needs,
        visibility: before.map_or("", |token| token.text).to_string(),
        is_generic,
        has_body: body.is_some(),
        inside: inside.cloned(),
    };
    Some((found, next))
}

/// The functions that a file declares, in their order: those at its top, and those inside something that holds functions.
pub fn declared(source: &str) -> Vec<Declared> {
    let all = tokens(source);
    // A comment between the word that opens something and its `{` is no part of what it is called.
    let blank = blank_of(source, &all);
    let mut found = vec![];
    let mut namespace = String::new();
    // What each open `{` belongs to: something that holds functions, or nothing for any other.
    let mut open: Vec<Option<Holder>> = vec![];
    // Where the word of such a thing is, until its `{` comes.
    let mut holder: Option<usize> = None;
    let mut i = 0;
    while let Some(token) = all.get(i) {
        let among = open.iter().all(Option::is_some);
        if token.is("{") {
            let held = |from: usize| Holder { kind: all[from].text.to_string(), head: words(&blank[all[from].end()..token.at]) };
            open.push(holder.take().filter(|_| among).map(held));
        } else if token.is("}") {
            open.pop();
            holder = None;
        } else if among && is_keyword(&all, i, &["namespace"]) && open.is_empty() {
            // A `namespace` that has no name yet isn't named by the word that begins the next thing.
            if let Some((last, next)) = dotted(&all, i + 1).filter(|_| !STARTS.contains(&all[i + 1].text)) {
                namespace = source[all[i + 1].at..all[last].end()].split_whitespace().collect();
                i = next;
                continue;
            }
        } else if among && token.is("fn") {
            if let Some((one, next)) = function(source, &all, i, &namespace, open.last().and_then(Option::as_ref)) {
                found.push(one);
                i = next;
                continue;
            }
        } else if among && is_keyword(&all, i, &HOLDERS) {
            holder = holder.or(Some(i));
        } else if among && is_keyword(&all, i, &STARTS) && !["pub", "priv", "extern"].contains(&token.text) {
            holder = None;
        }
        i += 1;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(source: &str) -> Vec<&str> {
        tokens(source).into_iter().map(|token| token.text).collect()
    }

    #[test]
    fn a_string_is_one_piece_whatever_is_in_it() {
        assert_eq!(texts(r#"a = "x { // y" b"#), ["a", "=", r#""x { // y""#, "b"]);
        assert_eq!(texts(r#"say("a \" { b") }"#), ["say", "(", r#""a \" { b""#, ")", "}"]);
        // Code in a string can have a string of its own, with a brace in it.
        assert_eq!(texts(r#"p("n: ${f("}")} end") q"#), ["p", "(", r#""n: ${f("}")} end""#, ")", "q"]);
        assert_eq!(texts(r#"p("$${ not code") q"#), ["p", "(", r#""$${ not code""#, ")", "q"]);
        assert_eq!(texts(r##"x = r#"a "b" { c"# y"##), ["x", "=", r##"r#"a "b" { c"#"##, "y"]);
        assert_eq!(texts(r#"b"{" c"}" d"#), ["b", r#""{""#, "c", r#""}""#, "d"]);
        // A name written with `r#` is a name, and a name that ends in `r` begins no raw string.
        assert_eq!(texts(r#"std.r#test.TempDir bar"x""#), ["std", ".", "r#test", ".", "TempDir", "bar", r#""x""#]);
        // A string that nothing closes takes the rest, as for whoever is still writing it.
        assert_eq!(texts("a \"b {\nc"), ["a", "\"b {\nc"]);
    }

    #[test]
    fn characters_hide_quotes_and_brackets_even_inside_interpolation() {
        for literal in [r#"'"'"#, r#"'\"'"#, r"'\''", r"'\\'", r"'\n'", "'{'", "'}'", "'('", "']'", "'é'"] {
            let source = format!("a {literal} // ignored\nb");
            assert_eq!(texts(&source), ["a", literal, "b"]);
            assert_eq!(words(&source), format!("a {literal} b"));
        }
        let interpolation = r#""value: ${f('"', '}', '\\')} end""#;
        assert_eq!(texts(&format!("{interpolation} next")), [interpolation, "next"]);
        for incomplete in ["'", "'\\", "'x\n'", "'\n'", "'ab'"] {
            assert_eq!(character(incomplete), None);
        }
    }

    #[test]
    fn a_comment_is_no_code() {
        assert_eq!(texts("a // b { \"\nc /// d\ne"), ["a", "c", "e"]);
        assert_eq!(texts("a -> b => c - > d"), ["a", "->", "b", "=>", "c", "-", ">", "d"]);
    }

    fn names(source: &str) -> Vec<String> {
        declared(source).iter().map(|f| format!("{} {}", f.line, f.full())).collect()
    }

    #[test]
    fn functions_are_found_with_their_places() {
        let source = "namespace pages\n\n/// Counts.\npub fn count(rows: u64, size: u64) -> u64\n    requires size > 0\n    ensures { n => n >= rows / size }\n{\n    rows / size\n}\n\nfn twice(n: u64) -> u64 { n + n }\n";
        let found = declared(source);
        assert_eq!(names(source), ["4 pages.count", "11 pages.twice"]);
        let count = &found[0];
        assert_eq!(&source[count.bytes.0..count.bytes.1], &source[source.find("pub fn").unwrap()..source.find("\n\nfn twice").unwrap()]);
        assert_eq!(&source[count.name_bytes.0..count.name_bytes.1], "count");
        // The head runs up to the body, with the clauses in it.
        assert!(source[count.bytes.0..count.head_end].ends_with("ensures { n => n >= rows / size }\n") && source[count.head_end..].starts_with("{\n    rows"));
        assert_eq!(&source[found[1].bytes.0..found[1].head_end], "fn twice(n: u64) -> u64 ");
        assert_eq!((count.visibility.as_str(), count.is_generic, count.has_body, &count.inside), ("pub", false, true, &None));
        assert_eq!((found[1].visibility.as_str(), found[1].last()), ("", "twice"));
        assert_eq!(&source[found[1].bytes.0..found[1].bytes.1], "fn twice(n: u64) -> u64 { n + n }");
    }

    #[test]
    fn each_form_of_a_function_is_read() {
        let source = r#"namespace shop.cart
pub struct Line { sku: str, qty: u64 = 1, each: fn(u64) -> u64 }
pub fn Line.total(l: Line) -> u64 { l.qty * 3 }
priv fn keep<T>(_v: T) {}
pub fn twice<T>(x: T, f: T -> T from { f }) -> T { f(f(x)) }
pub fn read(path: str) -> str needs { std.sys.Fs } fails { std.sys.IoError } { path }
pub fn open(path: str) -> fn(u64) -> u64 fails IoError { path }
test "a brace in a string" { assert "}" == "}" }
fn after() {}
namespace shop.other
fn here() { let s = "${after()} // not a comment"; if s == "{" { return } }
fn last() {}
"#;
        assert_eq!(
            names(source),
            [
                "3 shop.cart.Line.total",
                "4 shop.cart.keep",
                "5 shop.cart.twice",
                "6 shop.cart.read",
                "7 shop.cart.open",
                "9 shop.cart.after",
                "11 shop.other.here",
                "12 shop.other.last"
            ]
        );
        let found = declared(source);
        assert_eq!(found.iter().map(|f| f.is_generic).collect::<Vec<_>>(), [false, true, true, false, false, false, false, false]);
        assert_eq!(found[1].visibility, "priv");
        assert!(found.iter().all(|f| f.has_body && f.inside.is_none()));
        // The body of `read` is the last braces, not those of `needs` or `fails`. That of `open` follows a clause without braces.
        assert!(source[found[3].bytes.0..found[3].bytes.1].ends_with("{ path }"));
        assert!(source[found[4].bytes.0..found[4].bytes.1].ends_with("IoError { path }"));
    }

    #[test]
    fn what_is_inside_something_says_so() {
        let source = "namespace a\npub trait Show<T>: Eq {\n    fn show(x: Self) -> str\n    fn twice(x: Self) -> str { x.show() }\n}\nimpl Show for Line // of a line\n{\n    fn show(l: Line) -> str { \"line\" }\n}\nimpl<T> Show\n    for List<T> { fn show(l: List<T>) -> str { \"list\" } }\nimpl Line { pub fn Line.len(l: Line) -> u64 { 1 } }\npub fn top() { let f = { x => x }; f(1) }\nconst service: u64 = 5\npub struct S { a: u64 }\nfn end() {}\n";
        let found = declared(source);
        let said: Vec<_> = found.iter().map(|f| (f.full(), f.has_body, f.inside.as_ref().map(Holder::words))).collect();
        let wanted = [
            ("a.Show.show", false, Some("trait Show<T>: Eq")),
            ("a.Show.twice", true, Some("trait Show<T>: Eq")),
            ("a.Line.show", true, Some("impl Show for Line")),
            ("a.List<T>.show", true, Some("impl<T> Show for List<T>")),
            ("a.Line.Line.len", true, Some("impl Line")),
            ("a.top", true, None),
            ("a.end", true, None),
        ];
        assert_eq!(said, wanted.map(|(name, has_body, inside)| (name.to_string(), has_body, inside.map(str::to_string))));
    }

    #[test]
    fn comments_can_be_blanked_without_moving_anything() {
        let source = "fn f() // one \"\n{ \"// two\" } // é\n";
        let blank = blanked(source);
        assert_eq!(blank, "fn f()         \n{ \"// two\" }      \n");
        assert_eq!(blank.len(), source.len());
        assert_eq!((line_at(source, 0), line_at(source, source.find('{').unwrap())), (1, 2));
    }

    #[test]
    fn code_that_is_being_written_is_read_as_far_as_it_goes() {
        assert_eq!(names("namespace a\nfn f() { g(\nfn h() {}"), ["2 a.f"]);
        assert_eq!(names("namespace a\nfn f(x: u64\n"), Vec::<String>::new());
        assert_eq!(names("fn"), Vec::<String>::new());
        assert_eq!(names("pub fn f() -> u64"), ["1 f"]);
        assert_eq!(names("namespace\nfn f() {}"), ["2 f"]);
    }
}
