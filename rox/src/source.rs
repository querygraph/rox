//! Find the functions in a Rust file, and make copies of it with marks added.
//!
//! This isn't a Rust parser. It decides what to list and where to put a mark, never what is proved.
//! A mark in the wrong place makes Rattle refuse the copy. All offsets count characters, as Rattle's columns do.

use std::ops::Range;

pub type Text = Vec<char>;

pub fn text(string: &str) -> Text {
    string.chars().collect()
}

pub fn string(text: &[char]) -> String {
    text.iter().collect()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Raw,
    Text,
    Char,
    Lifetime,
    Word,
    Number,
    Mark,
}

#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub text: String,
    pub start: usize,
    pub end: usize,
}

impl Token {
    pub fn is(&self, text: &str) -> bool {
        self.text == text
    }

    pub fn is_word(&self) -> bool {
        self.kind == Kind::Word
    }

    pub fn is_in(&self, texts: &[&str]) -> bool {
        texts.contains(&self.text.as_str())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Function {
    pub name: String,
    /// The offset of its first word, such as `pub`.
    pub start: usize,
    /// The offset of the body's opening brace.
    pub body: usize,
    pub end: usize,
    /// Whether it, or its impl, has type parameters.
    pub generic: bool,
    /// Rattle's name for it, or nothing if Rox can't tell.
    pub rattle: String,
    /// The type that `self` has, or nothing.
    pub owner: String,
    /// The offset of its name.
    pub name_at: usize,
}

impl Function {
    /// Its name without what it is in.
    pub fn last(&self) -> &str {
        last(&self.name)
    }
}

pub fn last(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn starts(text: &[char], at: usize, with: &str) -> bool {
    with.chars().enumerate().all(|(i, c)| text.get(at + i) == Some(&c))
}

fn while_word(text: &[char], mut at: usize) -> usize {
    while text.get(at).is_some_and(|&c| is_word(c)) {
        at += 1;
    }
    at
}

fn raw_end(text: &[char], mut at: usize) -> Option<usize> {
    if matches!(text[at], 'b' | 'c') {
        at += 1;
    }
    if text.get(at) != Some(&'r') {
        return None;
    }
    let hashes = text[at + 1..].iter().take_while(|&&c| c == '#').count();
    at += 1 + hashes;
    if text.get(at) != Some(&'"') {
        return None;
    }
    (at + 1..text.len()).find(|&i| text[i] == '"' && text[i + 1..].iter().take(hashes).filter(|&&c| c == '#').count() == hashes).map(|i| i + 1 + hashes)
}

fn text_end(text: &[char], mut at: usize) -> Option<usize> {
    if matches!(text[at], 'b' | 'c') {
        at += 1;
    }
    if text.get(at) != Some(&'"') {
        return None;
    }
    at += 1;
    loop {
        match text.get(at)? {
            '"' => return Some(at + 1),
            '\\' => at += 2,
            _ => at += 1,
        }
    }
}

fn char_end(text: &[char], mut at: usize) -> Option<usize> {
    if text[at] == 'b' {
        at += 1;
    }
    if text.get(at) != Some(&'\'') {
        return None;
    }
    at += 1;
    let mut ends = vec![];
    match text.get(at)? {
        '\'' | '\n' => return None,
        '\\' => {
            let hex = |i: usize| text.get(i).is_some_and(char::is_ascii_hexdigit);
            if text.get(at + 1) == Some(&'x') && hex(at + 2) && hex(at + 3) {
                ends.push(at + 4);
            }
            if starts(text, at + 1, "u{") {
                ends.extend(text[at + 3..].iter().position(|&c| c == '}').map(|i| at + 3 + i + 1));
            }
            ends.push(at + 2);
        }
        _ => ends.push(at + 1),
    }
    ends.into_iter().find(|&end| text.get(end) == Some(&'\'')).map(|end| end + 1)
}

/// The line ends in some code, to put after what goes in its place, so that no line after it moves.
pub fn line_ends(code: &[char]) -> Text {
    code.iter().copied().filter(|&c| c == '\n').collect()
}

/// The same code without comments and line ends. A string can have one that it needs.
pub fn on_one_line(whole: &[char]) -> Option<Text> {
    let (mut made, mut at) = (vec![], 0);
    for token in tokens(whole) {
        if token.start > at && !made.is_empty() {
            made.push(' ');
        }
        if token.text.contains('\n') {
            return None;
        }
        made.extend(&whole[token.start..token.end]);
        at = token.end;
    }
    Some(made)
}

pub fn tokens(text: &[char]) -> Vec<Token> {
    let (mut found, mut at) = (vec![], 0);
    while at < text.len() {
        if starts(text, at, "/*") {
            at = comment_end(text, at);
            continue;
        }
        let c = text[at];
        if c.is_whitespace() {
            at += 1;
            continue;
        }
        if starts(text, at, "//") {
            at += text[at..].iter().take_while(|&&c| c != '\n').count();
            continue;
        }
        let (kind, end) = if let Some(end) = raw_end(text, at) {
            (Kind::Raw, end)
        } else if let Some(end) = text_end(text, at) {
            (Kind::Text, end)
        } else if let Some(end) = char_end(text, at) {
            (Kind::Char, end)
        } else if c == '\'' && while_word(text, at + 1) > at + 1 {
            (Kind::Lifetime, while_word(text, at + 1))
        } else if starts(text, at, "r#") && text.get(at + 2).is_some_and(|&c| is_word(c) && !c.is_numeric()) {
            (Kind::Word, while_word(text, at + 2))
        } else if is_word(c) && !c.is_numeric() {
            (Kind::Word, while_word(text, at))
        } else if c.is_numeric() && is_word(c) {
            let end = while_word(text, at);
            let more = text.get(end) == Some(&'.') && text.get(end + 1).is_some_and(|c| c.is_numeric());
            (Kind::Number, if more { while_word(text, end + 1) } else { end })
        } else {
            (Kind::Mark, at + if ["->", "=>", "::", "||"].iter().any(|mark| starts(text, at, mark)) { 2 } else { 1 })
        };
        found.push(Token { kind, text: string(&text[at..end]), start: at, end });
        at = end;
    }
    found
}

fn comment_end(text: &[char], mut at: usize) -> usize {
    let mut depth = 0;
    while at < text.len() {
        if starts(text, at, "/*") {
            depth += 1;
            at += 2;
        } else if starts(text, at, "*/") {
            depth -= 1;
            at += 2;
            if depth == 0 {
                return at;
            }
        } else {
            at += 1;
        }
    }
    text.len()
}

/// The index of the bracket that closes the one at `at`.
pub fn closing(items: &[Token], at: usize) -> usize {
    let mut waiting: Vec<&str> = vec![];
    for (i, item) in items.iter().enumerate().skip(at) {
        if item.kind != Kind::Mark {
            continue;
        }
        match item.text.as_str() {
            "(" => waiting.push(")"),
            "[" => waiting.push("]"),
            "{" => waiting.push("}"),
            other => {
                if waiting.last() == Some(&other) {
                    waiting.pop();
                    if waiting.is_empty() {
                        return i;
                    }
                }
            }
        }
    }
    items.len().saturating_sub(1)
}

/// The index of the first `{` or `;` that no other bracket holds, or None.
pub fn body_or_end(items: &[Token], mut at: usize) -> Option<usize> {
    while at < items.len() {
        if items[at].kind == Kind::Mark {
            // `<const N: usize = { 1 + 1 }>` and `Array<{ N + 1 }>` have a value in braces, which is no body.
            let is_value = |at: usize| {
                let after = items.get(closing(items, at) + 1);
                at > 0 && items[at].is("{") && items[at - 1].is_in(&["=", "<", ","]) && after.is_some_and(|t| t.is(",") || t.text.starts_with('>'))
            };
            if is_value(at) {
                at = closing(items, at);
            } else if items[at].is_in(&["{", ";", "}"]) {
                return Some(at);
            }
            if items[at].is_in(&["(", "["]) {
                at = closing(items, at);
            }
        }
        at += 1;
    }
    None
}

/// The text with a part made of spaces, and every line where it was.
pub fn blank(text: &mut [char], part: Range<usize>) {
    for c in &mut text[part] {
        if *c != '\n' {
            *c = ' ';
        }
    }
}

/// Whether an import begins here, and not the `use<..>` in a type.
pub fn is_import(items: &[Token], at: usize) -> bool {
    says(items, at, &["use"]) && !says(items, at + 1, &["<"])
}

/// Whether the texts at `at` are these.
pub fn says(items: &[Token], at: usize, words: &[&str]) -> bool {
    words.iter().enumerate().all(|(i, word)| items.get(at + i).is_some_and(|t| t.is(word)))
}

/// Where what belongs to the item at `at` begins: its other attributes, and the comments before them. Nothing may be left without its item.
pub fn before(items: &[Token], mut at: usize) -> usize {
    while at > 0 && items[at - 1].is("]") {
        let Some(open) = (0..at).rev().find(|&i| items[i].is("[") && closing(items, i) == at - 1) else { break };
        if open == 0 || !items[open - 1].is("#") {
            break;
        }
        at = open - 1;
    }
    at.checked_sub(1).map_or(0, |last| items[last].end)
}

pub fn functions(text: &[char]) -> Vec<Function> {
    let items = tokens(text);
    let mut found = vec![];
    walk(&items, 0..items.len(), &[], false, Some(&[]), "", &mut found);
    found
}

fn joined(path: &[String], name: &str, by: &str) -> String {
    path.iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join(by)
}

fn walk(items: &[Token], part: Range<usize>, path: &[String], generic: bool, prefix: Option<&[String]>, owner: &str, found: &mut Vec<Function>) {
    let (mut at, stop) = (part.start, part.end);
    while at < stop {
        let word = if items[at].is_word() { items[at].text.as_str() } else { "" };
        let following = items[..stop].get(at + 1);
        let block = || body_or_end(items, at);
        if word == "macro_rules" {
            at = closing(items, block().filter(|&b| b != 0).unwrap_or(stop - 1));
        } else if let Some(block) = Some(word).filter(|w| ["impl", "mod", "trait"].contains(w)).and_then(|_| block()).filter(|&b| b != 0 && items[b].is("{")) {
            let (end, head) = (closing(items, block), &items[at + 1..block]);
            let name = owner_of(head, word);
            let known = prefix.filter(|_| !(word == "impl" && head.iter().any(|t| t.is("for"))));
            let deeper = known.map(|p| {
                let mut p = p.to_vec();
                p.extend((word == "impl").then(|| "impl".to_string()));
                p.push(name.clone());
                p
            });
            let inside = [path, std::slice::from_ref(&name)].concat();
            walk(items, block + 1..end, &inside, word == "trait" || has_types(head), deeper.as_deref(), if word == "impl" { &name } else { "" }, found);
            at = end;
        } else if let ("fn", Some(following)) = (word, following.filter(|t| t.is_word())) {
            let Some(mut block) = block() else { return };
            if items[block].is("{") {
                let end = closing(items, block);
                found.push(Function {
                    name: joined(path, &following.text, "::"),
                    start: items[first_word(items, at)].start,
                    body: items[block].start,
                    end: items[end].end,
                    generic: generic || has_types(&items[at + 2..block]),
                    rattle: prefix.map(|p| joined(p, &following.text, "-")).unwrap_or_default(),
                    owner: owner.to_string(),
                    name_at: following.start,
                });
                let inside = [path, std::slice::from_ref(&following.text)].concat();
                walk(items, block + 1..end, &inside, generic, None, "", found);
                block = end;
            }
            at = block;
        }
        at += 1;
    }
}

/// The functions that each `macro_rules` in a file writes, with their places in the macro. A name that it is given isn't known.
pub fn macros(text: &[char]) -> Vec<(String, Vec<Function>)> {
    let items = tokens(text);
    let mut found: Vec<(String, Vec<Function>)> = vec![];
    for i in 0..items.len() {
        if items[i].is("macro_rules") && i + 3 < items.len() && items[i + 1].is("!") {
            let (start, end) = (items[i + 3].end, items[closing(&items, i + 3)].start);
            let mut inside = vec![' '; start];
            inside.extend(text.get(start..end).unwrap_or_default());
            put(&mut found, &items[i + 2].text, functions(&inside));
        }
    }
    found
}

/// Set a key in a list that keeps the order in which its keys came.
pub fn put<V>(map: &mut Vec<(String, V)>, key: &str, value: V) {
    match map.iter_mut().find(|(k, _)| k == key) {
        Some(entry) => entry.1 = value,
        None => map.push((key.to_string(), value)),
    }
}

pub fn get<'a, V>(map: &'a [(String, V)], key: &str) -> Option<&'a V> {
    map.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

/// The name of the outermost macro whose call is around an offset, or None.
pub fn called(text: &[char], offset: usize) -> Option<String> {
    let items = tokens(text);
    let mut i = 0;
    while i + 2 < items.len() {
        if items[i].is("macro_rules") {
            i = closing(&items, body_or_end(&items, i).unwrap_or(i));
        } else if items[i].is_word() && items[i + 1].is("!") && items[i + 2].is_in(&["(", "[", "{"]) {
            let end = closing(&items, i + 2);
            if items[i].start <= offset && offset < items[end].end {
                return Some(items[i].text.clone());
            }
            i = end;
        }
        i += 1;
    }
    None
}

/// The name of the `macro_rules` whose rules are around an offset.
pub fn macro_around(text: &[char], offset: usize) -> Option<String> {
    let items = tokens(text);
    let starts = (0..items.len()).filter(|&i| says(&items, i, &["macro_rules", "!"]) && i + 3 < items.len());
    let mut around = starts.filter(|&i| items[i + 3].start <= offset && offset < items[closing(&items, i + 3)].end);
    around.next_back().map(|i| items[i + 2].text.clone())
}

/// Where a file calls the macro of this name.
pub fn calls(text: &[char], name: &str) -> Vec<usize> {
    let items = tokens(text);
    (0..items.len()).filter(|&i| says(&items, i, &[name, "!"])).map(|i| items[i].start).collect()
}

/// The start, end and words of each `unsafe impl` of `Send` or `Sync`, which has no body to prove.
pub fn thread_impls(text: &[char]) -> Vec<(usize, usize, String)> {
    let (items, mut found) = (tokens(text), vec![]);
    for i in 0..items.len().saturating_sub(1) {
        if !says(&items, i, &["unsafe", "impl"]) {
            continue;
        }
        let Some(block) = body_or_end(&items, i).filter(|&b| items[b].is("{")) else { continue };
        let (end, words) = (closing(&items, block), &items[i + 1..block]);
        let Some(at) = words.iter().position(|t| t.is("for")).filter(|_| end == block + 1) else { continue };
        if words[at - 1].is_in(&["Send", "Sync"]) && !words[..at].iter().any(|t| t.is("!")) {
            let named = |t: &&Token| t.text.starts_with(char::is_alphabetic) && !t.is_in(&["dyn", "mut", "const"]);
            let of = words[at + 1..].iter().find(named).map_or("", |t| &t.text);
            found.push((items[i].start, items[end].end, format!("unsafe impl {} for {of}", words[at - 1].text)));
        }
    }
    found
}

/// The index where the item whose `fn`, `struct` or such is at `at` begins, after its attributes.
pub fn first_word(items: &[Token], mut at: usize) -> usize {
    while at > 0 && (items[at - 1].is_in(&["pub", "const", "async", "unsafe", "extern", "default"]) || items[at - 1].kind == Kind::Text) {
        at -= 1;
    }
    if at > 0
        && items[at - 1].is(")")
        && let Some(opening) = (0..at - 1).rev().find(|&i| items[i].is("(")).filter(|&i| i > 0)
        && items[opening - 1].is("pub")
    {
        return first_word(items, opening - 1);
    }
    at
}

/// The name to show for an `impl`, `mod` or `trait`.
fn owner_of(mut head: &[Token], word: &str) -> String {
    if word != "impl" {
        return head.first().map(|t| t.text.clone()).unwrap_or_default();
    }
    if head.first().is_some_and(|t| t.is("<")) {
        head = &head[angles(head)..];
    }
    if let Some(i) = (0..head.len()).find(|&i| head[i].is("for") && head.get(i + 1).is_some_and(|t| !t.is("<"))) {
        head = &head[i + 1..];
    }
    let names = head.iter().take_while(|t| !t.is_in(&["<", "where"])).filter(|t| t.is_word() && !t.is_in(&["mut", "dyn"]));
    names.last().map_or("impl".to_string(), |t| t.text.clone())
}

fn angles(head: &[Token]) -> usize {
    let mut depth = 0;
    for (i, token) in head.iter().enumerate() {
        depth += i32::from(token.is("<")) - i32::from(token.is(">"));
        if depth == 0 {
            return i + 1;
        }
    }
    head.len()
}

fn has_types(head: &[Token]) -> bool {
    if head.iter().any(|t| t.is("impl")) {
        return true;
    }
    if !head.first().is_some_and(|t| t.is("<")) {
        return false;
    }
    let inside = head.get(1..angles(head) - 1).unwrap_or_default();
    inside.iter().enumerate().any(|(i, t)| t.is_word() && (i == 0 || inside[i - 1].is(",")) && !t.is("const"))
}

#[derive(Clone, Debug, PartialEq)]
pub struct Loop {
    /// What Rattle calls it.
    pub name: String,
    pub start: usize,
    /// while, for or loop
    pub kind: String,
    /// A `while`'s, if it isn't a `while let`.
    pub condition: String,
}

/// The loops of a function, but not those of a function inside it.
pub fn loops(text: &[char], function: &Function) -> Vec<Loop> {
    let items: Vec<Token> = tokens(text).into_iter().filter(|t| function.body <= t.start && t.start < function.end).collect();
    let inner: Vec<Function> = functions(text).into_iter().filter(|f| function.body < f.start && f.start < function.end).collect();
    let mut found = vec![];
    for (i, token) in items.iter().enumerate() {
        if !token.is_word() || !token.is_in(&["while", "for", "loop"]) || inner.iter().any(|f| f.start <= token.start && token.start < f.end) {
            continue;
        }
        if token.is("for") && says(&items, i + 1, &["<"]) {
            continue;
        }
        let label = (i > 1 && items[i - 1].is(":") && items[i - 2].kind == Kind::Lifetime).then(|| &items[i - 2]);
        let stop = items[i..].iter().find(|t| t.is_in(&["in", "{"])).map_or(function.end, |t| t.start);
        let mut words = items[i + 1..].iter().filter(|t| t.start < stop && t.is_word() && !t.is_in(&["let", "mut", "ref", "Some", "Ok"]));
        let name = label.map_or_else(|| words.next().map(|t| format!("loop-{}", t.text)).unwrap_or_default(), |l| l.text[1..].to_string());
        let block = body_or_end(&items, i + 1).filter(|_| token.is("while") && !says(&items, i + 1, &["let"]));
        let condition = block.map(|b| string(&text[items[i + 1].start..items[b].start.max(items[i + 1].start)]).trim().to_string()).unwrap_or_default();
        found.push(Loop { name, start: label.unwrap_or(token).start, kind: token.text.clone(), condition });
    }
    found
}

/// A file with text inserted, which can map a position back.
#[derive(Clone, Debug, Default)]
pub struct Copy {
    insertions: Vec<(usize, Text)>,
    pub text: Text,
}

impl Copy {
    pub fn new(from: &[char], insertions: Vec<(usize, String)>) -> Copy {
        let mut insertions: Vec<(usize, String)> = insertions;
        insertions.sort();
        let (mut made, mut at) = (vec![], 0);
        for (offset, extra) in &insertions {
            made.extend(&from[at..*offset]);
            made.extend(extra.chars());
            at = *offset;
        }
        made.extend(&from[at..]);
        Copy { insertions: insertions.into_iter().map(|(at, extra)| (at, text(&extra))).collect(), text: made }
    }

    /// The offset in the file of a line and column of the copy.
    pub fn original(&self, line: usize, column: usize) -> usize {
        let before: usize = self.text.split(|&c| c == '\n').take(line.saturating_sub(1)).map(|l| l.len() + 1).sum();
        let mut at = (before + column).saturating_sub(1);
        for (offset, extra) in &self.insertions {
            if *offset >= at {
                break;
            }
            at = (*offset).max(at.saturating_sub(extra.len()));
        }
        at
    }
}

/// The parts between commas, outside of any brackets.
pub fn between_commas(items: &[Token], start: usize, end: usize) -> Vec<(usize, usize)> {
    let (mut found, mut depth, mut from) = (vec![], 0, start);
    for i in start..end {
        let is_arrow = i > start && items[i].is(">") && items[i - 1].is_in(&["-", "="]);
        depth += i32::from(items[i].is_in(&["<", "(", "[", "{"])) - i32::from(items[i].is_in(&[">", ")", "]", "}"]) && !is_arrow);
        if depth == 0 && items[i].is(",") {
            found.push((from, i));
            from = i + 1;
        }
    }
    found.push((from, end));
    found.into_iter().filter(|(from, to)| from < to).collect()
}
