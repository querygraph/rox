//! What a registry keeps about a Blood package.
//!
//! The registry's own checker is a script in Python. For the same package and the same Blood, Box gives the same bytes, so that
//! a report made here and one made there have the same hash. That is why this follows the script to the letter, also where the
//! script reads a file more roughly than `source.rs` does: it takes `//` for a comment inside a string too, and so does this.

use crate::blood::{self, Blood, Def, LIMIT, Sig, Silent, is_space, truthy};
use crate::package::{Package, is_test};
use crate::{Refused, Stop, Unavailable};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// How long a package's tests may take with one engine, in seconds.
pub const TESTS: u64 = 60;

/// Whether a character is one that Python's `\w` takes: a letter, a digit of any kind, or `_`.
fn is_word(c: char) -> bool {
    re!(r"^[\p{L}\p{N}_]$").is_match(c.encode_utf8(&mut [0; 4]))
}

/// Whether `text[start..end]` stands alone as a word, as Python's `\b` on both sides says.
fn is_alone(text: &str, start: usize, end: usize) -> bool {
    !text[..start].chars().next_back().is_some_and(is_word) && !text[end..].chars().next().is_some_and(is_word)
}

/// Where the character at `at` ends.
fn after(text: &str, at: usize) -> usize {
    at + text[at..].chars().next().map_or(1, char::len_utf8)
}

/// A text with one space between its words, as Python's `' '.join(text.split())` gives it.
pub fn joined(text: &str) -> String {
    text.split(is_space).filter(|word| !word.is_empty()).collect::<Vec<_>>().join(" ")
}

/// A file's text as Python reads it: each line end is one `\n`.
pub fn lines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

/// A `requires` or an `ensures` of a function.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clause {
    /// The word and the condition, with one space between all words: `requires size > 0`.
    pub said: String,
    /// Where its word begins in the text that it was read from.
    pub at: usize,
    /// Where it ends there: before the next clause or the body, or after the `}` that closes it.
    pub end: usize,
}

impl Clause {
    pub fn is_requires(&self) -> bool {
        self.said.starts_with("requires ")
    }
}

/// The `requires` and `ensures` between a function's name and its body, word for word. `at` is where the name ends.
///
/// A `{` outside all brackets is the body, unless it follows `ensures`, `needs`, `fails` or `from`. So a `requires` has no
/// braces of its own, and what stands in the braces of the other three is skipped.
pub fn clauses(text: &str, at: usize) -> Vec<Clause> {
    let pattern = re!(r#""(?:\\.|[^"\\])*"|[(\[{]|[)\]}]|requires|ensures|needs|fails|from"#);
    let mut found = vec![];
    let (mut depth, mut clause, mut start, mut from) = (0i64, "", at, at);
    let close = |found: &mut Vec<Clause>, clause: &str, start: usize, end: usize| {
        if clause == "requires" || clause == "ensures" {
            found.push(Clause { said: format!("{clause} {}", joined(&text[start..end])), at: start - clause.len(), end });
        }
    };
    while let Some(m) = pattern.find_at(text, from) {
        let word = m.as_str();
        from = m.end();
        if word.starts_with('"') {
            continue;
        }
        if ["(", "[", "{"].contains(&word) {
            if word == "{" && depth == 0 && ["", "requires"].contains(&clause) {
                close(&mut found, clause, start, m.start());
                break;
            }
            depth += 1;
        } else if [")", "]", "}"].contains(&word) {
            depth -= 1;
            if word == "}" && depth == 0 {
                close(&mut found, clause, start, m.end());
                clause = "";
            }
        } else if !is_alone(text, m.start(), m.end()) {
            // A part of a longer word. The search goes on from the next character, as it does in Python.
            from = after(text, m.start());
        } else if depth == 0 {
            close(&mut found, clause, start, m.start());
            (clause, start) = (word, m.end());
        }
    }
    found
}

/// The public functions that state a `requires` or an `ensures`, read from the source: Blood's list of signatures cuts an `ensures` off.
pub fn contracts(package: &Package) -> Result<Vec<Value>, Unavailable> {
    let mut all = vec![];
    for file in package.own() {
        all.extend(contracts_in(&package.text(file)?));
    }
    Ok(all)
}

/// The contracts that one file states.
fn contracts_in(source: &str) -> Vec<Value> {
    let mut all = vec![];
    let text = re!(r"//[^\n]*").replace_all(&lines(source), "").into_owned();
    // A file can have more than one namespace, and each lasts until the next.
    let pattern = re!(r"(?m)^[\s\x1c-\x1f]*namespace[\s\x1c-\x1f]+([\p{L}\p{N}_.]+)|pub fn ([\p{L}\p{N}_.]+)");
    let (mut space, mut from) = ("", 0);
    while let Some(found) = pattern.captures_at(&text, from) {
        let whole = found.get(0).expect("the whole match");
        from = whole.end();
        if let Some(named) = found.get(1) {
            space = named.as_str();
            continue;
        }
        if text[..whole.start()].chars().next_back().is_some_and(is_word) {
            from = after(&text, whole.start());
            continue;
        }
        let name = found.get(2).expect("the name");
        let said = clauses(&text, name.end());
        if !said.is_empty() {
            let count = |requires: bool| said.iter().filter(|clause| clause.is_requires() == requires).count();
            let texts: Vec<&str> = said.iter().map(|clause| clause.said.as_str()).collect();
            all.push(json!({"name": name.as_str(), "namespace": space, "requires": count(true), "ensures": count(false), "said": texts}));
        }
    }
    all
}

/// Where a check is and what it is, as a registry writes it: `file:line:col what`.
pub fn place(site: &blood::Site) -> String {
    format!("{}:{}:{} {}", site.file, site.line, site.col, site.what)
}

/// What Blood's prover says about each function. It lists all that it read, also those without a check. Blood's list of
/// signatures has the public ones, so that shows which of those it left out.
pub fn functions(sigs: &[&Sig], defs: &[&Def]) -> Vec<Value> {
    let public: BTreeSet<&str> = sigs.iter().map(|sig| sig.name.as_str()).collect();
    let read: BTreeSet<&str> = defs.iter().map(|def| def.name.as_str()).collect();
    let mut all: Vec<(&str, &str, Value)> = vec![];
    for def in defs {
        let proved = def.sites.iter().filter(|site| site.proved).count();
        let open: Vec<String> = def.sites.iter().filter(|site| !site.proved).map(place).collect();
        let is_public = public.contains(def.name.as_str());
        all.push((&def.file, &def.name, json!({"name": def.name, "file": def.file, "proved": proved, "open": open, "public": is_public})));
    }
    for sig in sigs.iter().filter(|sig| !read.contains(sig.name.as_str())) {
        let last = sig.name.rsplit('.').next().unwrap_or(&sig.name);
        let is_generic = regex::Regex::new(&format!(r"{}[\s\x1c-\x1f]*<", regex::escape(last))).is_ok_and(|generic| generic.is_match(&sig.sig));
        let skipped = if is_generic { "generic" } else { "other" };
        all.push((&sig.file, &sig.name, json!({"name": sig.name, "file": sig.file, "public": true, "proved": 0, "open": [], "skipped": skipped})));
    }
    all.sort_by(|a, b| (a.0, a.1).cmp(&(b.0, b.1)));
    all.into_iter().map(|each| each.2).collect()
}

/// Whether a function has a body after its name, which ends at `at`. A trait and a service can have the signature alone.
/// The text has no comments and no strings in it.
fn has_body(text: &str, at: usize) -> bool {
    let pattern = re!(r"[(\[{]|[)\]}]|;|requires|ensures|needs|fails|from|fn");
    let (mut depth, mut clause, mut from) = (0i64, "", at);
    while let Some(m) = pattern.find_at(text, from) {
        let word = m.as_str();
        from = m.end();
        if depth == 0 && word == "{" {
            if ["", "requires"].contains(&clause) {
                return true;
            }
            (depth, clause) = (1, "");
        } else if ["(", "[", "{"].contains(&word) {
            depth += 1;
        } else if [")", "]", "}"].contains(&word) {
            if depth == 0 {
                return false;
            }
            depth -= 1;
        } else if word != ";" && !is_alone(text, m.start(), m.end()) {
            from = after(text, m.start());
        } else if depth == 0 && [";", "fn"].contains(&word) {
            return false;
        } else if depth == 0 {
            clause = word;
        }
    }
    false
}

/// The functions that Blood's prover passes over without counting them: a method of an `impl`, one with a body in a `trait`,
/// and an operation of a `layer`. Blood only says how many definitions it didn't read, and that number has structs and tests in it.
pub fn unread(package: &Package) -> Result<Vec<Value>, Unavailable> {
    let mut all = vec![];
    for file in package.own() {
        all.extend(unread_in(file, &package.text(file)?));
    }
    Ok(all)
}

/// Those functions of one file.
fn unread_in(file: &str, source: &str) -> Vec<Value> {
    let mut all = vec![];
    // The same number of characters without comments and strings, so that every place stays where it is.
    let spaces = |found: &regex::Captures| found[0].chars().map(|c| if c == '\n' { '\n' } else { ' ' }).collect::<String>();
    let text = re!(r#""(?:\\.|[^"\\])*"|//[^\n]*"#).replace_all(&lines(source), spaces).into_owned();
    let pattern = re!(r"(?m)^[\s\x1c-\x1f]*namespace[\s\x1c-\x1f]+([\p{L}\p{N}_.]+)|[{}]|impl|trait|layer|fn");
    let (mut space, mut depth, mut block, mut start, mut from) = ("", 0i64, "", 0, 0);
    // What each such function is inside of, and its name without and with the trait that it is of.
    let mut methods: Vec<(&str, String, String)> = vec![];
    while let Some(found) = pattern.captures_at(&text, from) {
        let whole = found.get(0).expect("the whole match");
        let word = whole.as_str();
        from = whole.end();
        if let Some(named) = found.get(1) {
            space = named.as_str();
        } else if word == "{" {
            depth += 1;
        } else if word == "}" {
            depth -= 1;
            if depth == 0 {
                block = "";
            }
        } else if !is_alone(&text, whole.start(), whole.end()) {
            from = after(&text, whole.start());
        } else if depth == 0 && word != "fn" {
            (block, start) = (word, whole.end());
        } else if depth == 0 {
            block = "";
        } else if depth == 1 && !block.is_empty() && word == "fn" {
            let Some(name) = re!(r"^[\s\x1c-\x1f]*([\p{L}\p{N}_.]+)").captures(&text[whole.end()..]).and_then(|name| name.get(1)) else { continue };
            if !has_body(&text, whole.end() + name.end()) {
                continue;
            }
            let head = joined(&text[start..start + text[start..].find('{').unwrap_or(0)]);
            // The trait that an `impl` is of, if it is of one, and the type. Anything else has a name only.
            let (of, owner) = if block == "impl" {
                head.rsplit_once(" for ").unwrap_or(("", head.as_str()))
            } else {
                ("", head.split(|c: char| [':', '<', '('].contains(&c) || is_space(c)).next().unwrap_or_default())
            };
            let name = name.as_str();
            let named = |parts: &[&str]| parts.iter().filter(|part| !part.is_empty()).copied().collect::<Vec<_>>().join(".");
            methods.push((block, named(&[space, owner, name]), named(&[space, owner, of, name])));
        }
    }
    // One type can have the same method from two traits. Then each has the name of its trait too.
    for (block, short, full) in &methods {
        let is_alone = methods.iter().filter(|other| other.1 == *short).count() == 1;
        all.push(json!({"name": if is_alone { short } else { full }, "file": file, "public": true, "proved": 0, "open": [], "skipped": block}));
    }
    all
}

/// An answer of Blood's that has to be a good one, or the package is refused.
fn good(blood: &dyn Blood, words: &[&str]) -> Result<Value, Stop> {
    let (answer, said) = blood::told(blood, words, LIMIT).map_err(|silent| Unavailable(silent.said(words)))?;
    if said.status != 0 || !answer.get("ok").is_none_or(truthy) {
        let shown = words.iter().take(3).copied().collect::<Vec<_>>().join(" ");
        let why = Some(blood::why(&answer)).filter(|why| !why.is_empty()).unwrap_or_else(|| blood::start(&said.err));
        return Err(Refused(format!("blood {shown}: {why}")).into());
    }
    Ok(answer)
}

/// What the package's tests did with each engine. A package whose tests fail with the native engine is refused.
fn tests(blood: &dyn Blood) -> Result<Value, Stop> {
    let mut all = Map::new();
    for engine in ["native", "vm"] {
        let words = ["test", "--engine", engine];
        let answer = match blood::answer(blood, &words, TESTS) {
            Ok((answer, _)) => answer,
            Err(Silent::Late(_)) if engine == "native" => return Err(Refused(format!("its tests take more than {TESTS} seconds")).into()),
            Err(Silent::Late(_)) => {
                all.insert(engine.to_string(), json!({"stopped_after_seconds": TESTS}));
                continue;
            }
            Err(silent) => return Err(Unavailable(silent.said(&words)).into()),
        };
        let malformed = || Unavailable(format!("Blood gave an incomplete or inconsistent {engine} test report."));
        let choices = answer["choices"].as_array().ok_or_else(malformed)?;
        let mut counts = Map::new();
        for key in ["picked", "passed", "failed", "refused", "cached"] {
            counts.insert(key.to_string(), json!(answer[key].as_u64().ok_or_else(malformed)?));
        }
        if answer["ok"] == true && (counts["failed"] != 0 || counts["refused"] != 0 || counts["passed"] != counts["picked"]) {
            return Err(malformed().into());
        }
        let picked = truthy(&counts["picked"]);
        let cases = choices.iter().try_fold(0u64, |sum, choice| sum.checked_add(choice["observation"]["ran"].as_u64().unwrap_or(0)));
        counts.insert("cases".to_string(), json!(cases.ok_or_else(malformed)?));
        all.insert(engine.to_string(), Value::Object(counts));
        for (key, from) in [("compiler", "compiler_hash"), ("target", "target")] {
            let value = Some(&answer[from]).filter(|value| truthy(value)).or(all.get(key)).cloned().unwrap_or(Value::Null);
            all.insert(key.to_string(), value);
        }
        if engine == "native" && !truthy(&answer["ok"]) && picked {
            let bad: Vec<&str> =
                choices.iter().filter(|choice| choice["observation"]["stop"] != "Complete").filter_map(|choice| choice["name"].as_str()).collect();
            let said = if bad.is_empty() { blood::why(&answer) } else { bad.join(", ") };
            return Err(Refused(format!("its tests fail: {}", said.chars().take(300).collect::<String>())).into());
        }
    }
    Ok(Value::Object(all))
}

/// What Python's `for` goes through in a value of an answer, if it is something that the registry's checker can go on with:
/// the items of a list, and nothing for an empty object or an empty text. With anything else the checker stops without a report.
fn each_of(value: &Value) -> Option<Vec<&Value>> {
    match value {
        Value::Array(all) => Some(all.iter().collect()),
        Value::Object(all) if all.is_empty() => Some(vec![]),
        Value::String(text) if text.is_empty() => Some(vec![]),
        _ => None,
    }
}

/// Whether Python calls a value of an answer equal to a count. For Python, `true` is 1 and `false` is 0, and `2.0` is 2.
fn equals(value: &Value, count: u64) -> bool {
    match value {
        Value::Bool(yes) => u64::from(*yes) == count,
        Value::Number(number) => number.as_u64().map_or_else(|| number.as_f64() == Some(count as f64), |whole| whole == count),
        _ => false,
    }
}

/// Refuses an answer of Blood's prover whose own counts don't agree with its list of checks, for the package and for each
/// function. Beside the list, Blood says how many checks it proved and how many stay in the program. A list that was cut
/// short must not make a function look proved. The registry's checker has the same rule, and this follows it.
fn whole(profile: &Value) -> Result<(), Stop> {
    let strange = |what: &str| Unavailable(format!("Blood's prover answers in a form that this Box doesn't know ({what})."));
    let mut named: Vec<(&str, &Value)> = vec![("the package", profile)];
    for def in profile["defs"].as_array().into_iter().flatten() {
        let name = def.as_object().and_then(|def| def.get("name")).and_then(Value::as_str);
        named.push((name.ok_or_else(|| strange("a function without a name"))?, def));
    }
    for (name, of) in named {
        // For the package these are its functions, and for a function it is the function itself.
        let parts = match of.get("defs") {
            Some(list) => each_of(list).ok_or_else(|| strange("something else than a list of functions"))?,
            None => vec![of],
        };
        let (mut proved, mut left) = (0, 0);
        for part in parts {
            let sites = part.as_object().ok_or_else(|| strange("something else than a function"))?.get("sites");
            for site in sites.map_or(Some(vec![]), each_of).ok_or_else(|| strange("something else than a list of checks"))? {
                let is_proved = site.as_object().and_then(|site| site.get("proved")).ok_or_else(|| strange("a check that doesn't say whether it is proved"))?;
                proved += u64::from(equals(is_proved, 1));
                left += u64::from(equals(is_proved, 0));
            }
        }
        // A count that is missing, or that Python takes for nothing, counts as 0.
        let said = |key: &str, listed: u64| of.get(key).filter(|count| truthy(count)).map_or(listed == 0, |count| equals(count, listed));
        if !(said("proved", proved) && said("checked", left)) {
            return Err(Refused(format!("blood's own counts don't agree with its list of checks in {name}")).into());
        }
    }
    Ok(())
}

/// Everything that one compiler can tell about a package: what a registry adds to a report beside where the package came from.
pub fn look(blood: &dyn Blood, package: &Package) -> Result<Value, Stop> {
    good(blood, &["check"])?;
    let map = good(blood, &["map", ".", "--sig"])?;
    let listed =
        Vec::<Sig>::deserialize(&map["sigs"]).map_err(|error| Unavailable(format!("`blood map` answers in a form that this Box doesn't know ({error}).")))?;
    let sigs: Vec<&Sig> = listed.iter().filter(|sig| sig.visibility == "pub" && package.has(&sig.file).is_some()).collect();
    let mut api: Vec<&str> = sigs.iter().map(|sig| sig.sig.as_str()).collect();
    api.sort();
    let tests = tests(blood)?;
    let words = ["profile", "--prove", "."];
    let (profile, _) = blood::answer(blood, &words, LIMIT).map_err(|silent| Unavailable(silent.said(&words)))?;
    // An answer that Blood refused has only a number where the list of functions should be. Then there is no answer.
    let has_list = profile.get("defs").is_some_and(Value::is_array);
    // Blood also says that it failed if a package has nothing to prove but does have a test. That is an answer, and no fault.
    let is_ok = has_list && (truthy(&profile["ok"]) || blood::had_nothing_to_prove(&profile));
    if is_ok {
        whole(&profile)?;
    }
    let all = if has_list { &profile["defs"] } else { &json!([]) };
    let all = Vec::<Def>::deserialize(all).map_err(|error| Unavailable(format!("Blood's prover answers in a form that this Box doesn't know ({error}).")))?;
    let defs: Vec<&Def> = all.iter().filter(|def| !is_test(&def.file) && !def.file.contains(".blood/")).collect();
    let sites: Vec<&blood::Site> = defs.iter().flat_map(|def| &def.sites).collect();
    let left: Vec<String> = sites.iter().filter(|site| !site.proved).map(|site| place(site)).collect();
    let skipped = profile.get("skipped_fns").cloned().unwrap_or(json!(0));
    if !is_ok && !blood::why_is_plain(&profile) {
        return Err(
            Unavailable("Blood's prover gives its reason in a form that this Box doesn't know, so Box can't write it as a registry does.".to_string()).into()
        );
    }
    let safety = if is_ok {
        json!({"proved": sites.len() - left.len(), "total": sites.len(), "skipped_functions": skipped, "at_run_time": left})
    } else {
        json!({"unavailable": blood::why(&profile)})
    };
    let mut listed = vec![];
    if is_ok {
        listed = functions(&sigs.iter().copied().filter(|sig| sig.kind == "fn").collect::<Vec<_>>(), &defs);
        listed.extend(unread(package)?);
        let key = |each: &Value| (each["file"].as_str().unwrap_or_default().to_string(), each["name"].as_str().unwrap_or_default().to_string());
        listed.sort_by_key(key);
    }
    let functions = listed;
    let mut native = BTreeSet::new();
    for file in &package.files {
        if re!(r"std\.Unsafe|extern service|@export").is_match(&package.text(file)?) {
            native.insert(file);
        }
    }
    let version = blood.ask(&["--version"], LIMIT).map_err(|silent| Unavailable(silent.said(&["--version"])))?;
    if version.status != 0 {
        let said = if version.err.is_empty() { &version.out } else { &version.err };
        return Err(Refused(format!("blood --version: {}", blood::start(said))).into());
    }
    let contracts = contracts(package)?;
    Ok(
        json!({"compiler": blood::stripped(&version.out), "api": api, "tests": tests, "safety": safety, "functions": functions, "contracts": contracts, "native_or_unsafe": native}),
    )
}

/// A value as Python's `json.dump(value, indent=1)` writes it: one space for each level, and `\u` for all that isn't ASCII.
pub fn dump(value: &Value) -> String {
    let mut text = String::new();
    write(value, 0, &mut text);
    text
}

fn write(value: &Value, level: usize, to: &mut String) {
    let line = |to: &mut String, level: usize| {
        to.push('\n');
        to.push_str(&" ".repeat(level));
    };
    match value {
        Value::Array(all) if !all.is_empty() => {
            to.push('[');
            for (i, each) in all.iter().enumerate() {
                to.push_str(if i > 0 { "," } else { "" });
                line(to, level + 1);
                write(each, level + 1, to);
            }
            line(to, level);
            to.push(']');
        }
        Value::Object(all) if !all.is_empty() => {
            to.push('{');
            for (i, (key, each)) in all.iter().enumerate() {
                to.push_str(if i > 0 { "," } else { "" });
                line(to, level + 1);
                quote(key, to);
                to.push_str(": ");
                write(each, level + 1, to);
            }
            line(to, level);
            to.push('}');
        }
        Value::String(text) => quote(text, to),
        // Nothing else has a character that Python writes another way: an empty list or object, a number, true, false and null.
        other => to.push_str(&other.to_string()),
    }
}

fn quote(text: &str, to: &mut String) {
    to.push('"');
    for c in text.chars() {
        match c {
            '"' => to.push_str("\\\""),
            '\\' => to.push_str("\\\\"),
            '\n' => to.push_str("\\n"),
            '\r' => to.push_str("\\r"),
            '\t' => to.push_str("\\t"),
            '\u{8}' => to.push_str("\\b"),
            '\u{c}' => to.push_str("\\f"),
            ' '..='~' => to.push(c),
            _ => c.encode_utf16(&mut [0; 2]).iter().for_each(|unit| to.push_str(&format!("\\u{unit:04x}"))),
        }
    }
    to.push('"');
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(text: &str, name: &str) -> Vec<String> {
        clauses(text, text.find(name).unwrap() + name.len()).into_iter().map(|clause| clause.said).collect()
    }

    #[test]
    fn clauses_are_read_word_for_word() {
        let text = "pub fn count(rows: u64, size: u64) -> u64\n    requires size > 0\n    ensures { n =>\n        n >= rows / size }\n{\n    rows / size\n}\n";
        assert_eq!(said(text, "count"), ["requires size > 0", "ensures { n => n >= rows / size }"]);
        let found = clauses(text, text.find("count").unwrap() + 5);
        assert_eq!(&text[found[1].at..found[1].at + 7], "ensures");
        // The braces of `needs` and `fails` are no body, and a word inside brackets is no clause.
        let text = "fn read(path: str, f: T -> T from { f }) -> str needs { std.sys.Fs } fails { IoError } requires path.len() > 0 { path }";
        assert_eq!(said(text, "read"), ["requires path.len() > 0"]);
        // A string can have a brace or a word of a clause in it.
        assert_eq!(
            said(r#"fn f(x: str) -> str requires x != "{ ensures" ensures { r => r != "}" } { x }"#, "f"),
            [r#"requires x != "{ ensures""#, r#"ensures { r => r != "}" }"#]
        );
        // A longer word that has one in it is none.
        assert_eq!(said("fn f(x: u64) -> u64 requires x < from_requires { x }", "fn f"), ["requires x < from_requires"]);
        // Blood takes several clauses of a kind, in any order. Each is one entry with its own words, in the order of the text.
        let text =
            "fn f(a: u32, b: u32) -> u32\n    ensures { r => r >= a }\n    requires a <= 100\n    ensures { s => s >= b }\n    requires b <= 100\n{ a + b }";
        assert_eq!(said(text, "fn f"), ["ensures { r => r >= a }", "requires a <= 100", "ensures { s => s >= b }", "requires b <= 100"]);
        let found = contracts_in(&format!("namespace words;\npub {text}\n"));
        assert_eq!((found.len(), &found[0]["requires"], &found[0]["ensures"]), (1, &json!(2), &json!(2)));
        assert_eq!(found[0]["said"], json!(["ensures { r => r >= a }", "requires a <= 100", "ensures { s => s >= b }", "requires b <= 100"]));
        // No clause, a function without a body, and a text that ends early.
        assert_eq!(said("fn f() { 1 }", "fn f"), Vec::<String>::new());
        assert_eq!(said("fn f() -> u64 requires x", "fn f"), Vec::<String>::new());
        assert_eq!(said("fn f() -> u64 ensures { r => r > 0 }", "fn f"), ["ensures { r => r > 0 }"]);
    }

    #[test]
    fn python_s_words_and_spaces_are_kept() {
        assert_eq!(joined(" a\t\nb\u{1c}c\u{a0}d  "), "a b c d");
        assert_eq!(lines("a\r\nb\rc\n"), "a\nb\nc\n");
        assert!(is_word('é') && is_word('_') && is_word('٣') && !is_word('-') && !is_word('\u{301}'));
        assert!(is_alone("a from b", 2, 6) && !is_alone("afrom b", 1, 5) && !is_alone("from_ b", 0, 4));
    }

    #[test]
    fn a_report_is_written_as_python_writes_it() {
        let report =
            json!({"name": "é\"\\\n\t\u{7f}\u{1f600}", "api": [], "tests": {}, "deps": ["a", 1, true, null], "safety": {"proved": 5, "at_run_time": []}});
        let wanted = "{\n \"name\": \"\\u00e9\\\"\\\\\\n\\t\\u007f\\ud83d\\ude00\",\n \"api\": [],\n \"tests\": {},\n \"deps\": [\n  \"a\",\n  1,\n  true,\n  null\n ],\n \"safety\": {\n  \"proved\": 5,\n  \"at_run_time\": []\n }\n}";
        assert_eq!(dump(&report), wanted);
    }
}
