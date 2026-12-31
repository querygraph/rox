//! Look for a `requires` that makes a function provable. Each step that can trap says what it needs of
//! the parameters. This tries those conditions and drops the ones that the proof can do without.
use crate::{
    blood::{self, Function, Known},
    circuit::{glance, limited},
    expr::Ty,
    model,
    package::Package,
    report::pretty,
};
use anyhow::Result;
use serde_json::json;
use std::collections::{BTreeMap, BTreeSet};

/// More conditions than this would be no help to a person.
const MOST: usize = 16;
/// How often a new condition of one function may reach its callers.
const ROUNDS: usize = 6;
/// The bindings of all proofs that one question about a function may take: as it is, and with some conditions.
const WORK: usize = 2_000_000;
const MORE: usize = 4_000_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Found {
    /// It has a proof as it is, or with these conditions.
    Proved(Vec<String>),
    Open(String),
}

/// The text with these conditions in its `requires`, after what stands there.
pub fn amended(text: &str, f: &Function, more: &[String]) -> String {
    if more.is_empty() {
        return text.to_owned();
    }
    let (from, to) = f.place;
    let (old, all) = (text[from..to].trim(), more.join(" && "));
    let clause = if old.is_empty() { format!("requires {all}\n") } else { format!("({old}) && {all}\n") };
    format!("{}{clause}{}", &text[..from], &text[to..])
}

/// The text with these clauses about the result `r` too. Only for a function without an `ensures`.
pub fn promising(text: &str, f: &Function, more: &[String], gives: &[String]) -> String {
    if gives.is_empty() {
        return amended(text, f, more);
    }
    let rest = &text[f.place.1..];
    let whole = amended(text, f, more);
    let head = &whole[..whole.len() - rest.len()];
    format!("{} ensures {{ r => {} }}\n{rest}", head.trim_end(), gives.join(" && "))
}

/// What the caller of a function with a loop may want to know, since it sees only the contract: is the result an index?
fn offers(f: &Function) -> Vec<String> {
    fn lengths(name: String, ty: &Ty, all: &mut Vec<String>) {
        match ty {
            Ty::Seq(_) => all.push(format!("{name}.len()")),
            Ty::Struct(s) if name.matches('.').count() < 2 => {
                s.fields.iter().for_each(|field| lengths(format!("{name}.{}", field.name), &field.ty, all));
            }
            _ => {}
        }
    }
    let gives = f.signature.rsplit("->").next().unwrap_or("").trim();
    let width = gives.strip_prefix('u').and_then(|w| w.split(|c: char| !c.is_ascii_digit()).next()).and_then(|w| w.parse::<u8>().ok());
    let Some(width) = width.filter(|_| f.signature.contains("->")) else { return vec![] };
    let real = f.params.iter().filter(|(name, _)| name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    if f.loops.is_empty() || !f.ensures.is_empty() || real.clone().any(|(name, _)| name == "r") {
        return vec![];
    }
    let result = if width == 64 { "r" } else { "r.to_u64()" };
    let mut all = vec![];
    for (name, ty) in real {
        if *ty == Ty::Word(width) {
            all.push(format!("r <= {name}"));
        }
        let mut found = vec![];
        lengths(name.clone(), ty, &mut found);
        all.extend(found.into_iter().map(|len| format!("{result} < {len}")));
    }
    all.truncate(MOST);
    all
}

/// How a function is read: with the code of each call in it, or apart from it.
type How = fn(&str, &str, &Known) -> Result<Function>;

fn proved(how: How, name: &str, text: &str, known: &mut Known) -> Result<bool> {
    // An inner call of the function has the same contract.
    let old = known.contains_key(name).then(|| known.insert(name.to_owned(), Ok(text.to_owned()))).flatten();
    let found = how(name, text, known).and_then(|f| glance(|| model::lower(&f)));
    if let Some(old) = old {
        known.insert(name.to_owned(), old);
    }
    Ok(model::proved(&found?))
}

/// The conditions, and the conditions with them that the text needs. `known` has the texts of the other functions.
/// Also say whether a limit stopped it.
fn find(how: How, name: &str, text: &str, known: &mut Known) -> (Found, BTreeSet<String>, bool) {
    let f = match blood::read(name, text, known) {
        Ok(f) => f,
        Err(e) => return (Found::Open(format!("{e:#}")), BTreeSet::new(), false),
    };
    let uses = f.edges.iter().map(|(_, name)| name.clone()).collect();
    // Without a condition a wrong guess about a loop can take all the work there is. So this has its own.
    let (plain, short) = limited(WORK, || proved(how, name, text, known));
    match plain {
        Ok(true) => return (Found::Proved(vec![]), uses, false),
        Err(e) if !short => return (Found::Open(format!("{e:#}")), uses, false),
        _ => {}
    }
    // A condition that Box can't read spoils the others.
    let readable = |w: &String| blood::read(name, &amended(text, &f, std::slice::from_ref(w)), known).is_ok();
    let mut seen = BTreeSet::new();
    let all = f.wants.iter().map(|w| blood::unmarked(w)).filter(|(w, _)| seen.insert(w.clone())).take(4 * MOST);
    let all = all.filter(|(w, _)| readable(w)).collect::<Vec<_>>();
    let mut spent = false;
    // Each question has the same work, so the order doesn't decide which conditions stay.
    let mut try_with = |more: &[String], work: usize| {
        let (found, limit) = limited(work, || proved(how, name, &amended(text, &f, more), known));
        spent |= limit;
        matches!(found, Ok(true))
    };
    if all.is_empty() {
        return (Found::Open("no step that can trap gives a condition on the parameters".into()), uses, short);
    }
    if all.iter().filter(|(_, guess)| *guess == 0).count() > MOST {
        return (Found::Open("too many conditions".into()), uses, short);
    }
    // First what each step asks for by itself, then with the guesses about loops, with calls, and with both.
    // More conditions can hide a proof.
    let mut tried = vec![];
    for tiers in [&[0][..], &[0, 1], &[0, 2], &[0, 1, 2]] {
        let mut kept = all.iter().filter(|(_, guess)| tiers.contains(guess)).map(|(w, _)| w.clone()).collect::<Vec<_>>();
        if kept.is_empty() || tried.contains(&kept) || !try_with(&kept, MORE) {
            tried.push(kept);
            continue;
        }
        for i in (0..kept.len()).rev() {
            let one = kept.remove(i);
            // A condition that stays only for want of work would mislead.
            if !try_with(&kept, 4 * MORE) {
                kept.insert(i, one);
            }
        }
        if kept.len() <= MOST {
            return (Found::Proved(kept), uses, false);
        }
        return (Found::Open("too many conditions".into()), uses, spent || short);
    }
    (Found::Open("the conditions that Box found are not enough".into()), uses, spent || short)
}

/// Every selected function with the conditions it needs, given those that its callees need.
pub fn search(package: &Package) -> BTreeMap<String, (Found, Vec<String>)> {
    let mut known = package.known.clone();
    let mut all: BTreeMap<String, (Found, BTreeSet<String>)> = BTreeMap::new();
    let mut promises: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut changed: Option<BTreeSet<String>> = None;
    for _ in 0..ROUNDS {
        let mut now = BTreeSet::new();
        for d in package.definitions.iter().filter(|d| d.model().is_ok()) {
            let again = match (&changed, all.get(&d.name)) {
                (Some(changed), Some((_, uses))) => uses.iter().any(|u| changed.contains(u) || now.contains(u)),
                _ => true,
            };
            if !again {
                continue;
            }
            let (mut found, uses, mut spent) = find(blood::search, &d.name, &d.text, &mut known);
            if spent && matches!(found, Found::Open(_)) {
                // Apart from its calls it has the same work again.
                let (other, _, limit) = find(blood::apart, &d.name, &d.text, &mut known);
                if matches!(other, Found::Proved(_)) {
                    (found, spent) = (other, false);
                }
                spent |= limit;
            }
            if spent && matches!(found, Found::Open(_)) {
                found = Found::Open("the search for conditions exceeded its limit".into());
            }
            if all.get(&d.name).is_some_and(|(old, _)| *old == found) {
                continue;
            }
            if known.contains_key(&d.name) {
                let more = if let Found::Proved(more) = &found { &more[..] } else { &[] };
                let mut gives = vec![];
                if let (Found::Proved(_), Ok(f)) = (&found, d.model()) {
                    let mut holds = |one: &String| {
                        let text = promising(&d.text, f, more, std::slice::from_ref(one));
                        matches!(limited(WORK, || proved(blood::search, &d.name, &text, &mut known)).0, Ok(true))
                    };
                    gives = offers(f).into_iter().filter(|one| holds(one)).collect();
                }
                let text = d.model().map_or(d.text.clone(), |f| promising(&d.text, f, more, &gives));
                promises.insert(d.name.clone(), gives);
                if known.insert(d.name.clone(), Ok(text.clone())) != Some(Ok(text)) {
                    now.insert(d.name.clone());
                }
            }
            all.insert(d.name.clone(), (found, uses));
        }
        if now.is_empty() {
            break;
        }
        changed = Some(now);
    }
    let mut gives = |name: &str| promises.remove(name).unwrap_or_default();
    all.into_iter().map(|(name, (found, _))| (name.clone(), (found, gives(&name)))).collect()
}

/// No kernel runs here, and Blood hasn't seen the conditions. They are a proposal to the author.
pub fn report(package: &Package, json: bool) -> Result<String> {
    let all = search(package);
    let mut rows = vec![];
    let mut text = String::from("Conditions with which Box finds a proof. Nothing was checked by a kernel. A condition can be stronger than needed.\n");
    for d in &package.definitions {
        let (state, needs, why) = match all.get(&d.name).map(|(found, _)| found) {
            Some(Found::Proved(needs)) if needs.is_empty() => ("as it is", vec![], None),
            Some(Found::Proved(needs)) => ("with these conditions", needs.clone(), None),
            Some(Found::Open(why)) => ("open", vec![], Some(why.clone())),
            None => ("no model", vec![], d.model().err().map(|e| format!("{e:#}"))),
        };
        if !needs.is_empty() {
            text.push_str(&format!("{}:{}  {}\n    requires {}\n", d.file, d.line, d.name, needs.join(" && ")));
        }
        let gives = all.get(&d.name).map_or(&[][..], |(_, gives)| gives);
        if !gives.is_empty() {
            text.push_str(&format!("{}:{}  {}\n    ensures {{ r => {} }}\n", d.file, d.line, d.name, gives.join(" && ")));
        }
        rows.push(json!({"function":d.name,"file":d.file,"line":d.line,"found":state,"requires":needs,"ensures":gives,"why":why}));
    }
    if json { pretty(&json!({"format":"box-requires-1","unit":package.unit,"rows":rows})) } else { Ok(text) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_that_a_proof_needs() {
        let texts = [
            ("S", "pub struct S { rows: Vec<u32>, n: u32 }"),
            ("LIMIT", "const LIMIT: u32 = 9"),
            ("S.at", "fn S.at(s: S, t: u32) -> u32 { s.rows[t.to_u64()] }"),
            ("slot", "fn slot(h: u64, mask: u64) -> u64 { let y = h ^ (h >> 31)\n (y >> 5) & mask }"),
            ("low", "fn low(n: u8) -> u8 requires n > 3 { n - 3 }"),
            ("Node", "pub enum Node { App(u32, u32), Var(u32), Nil }"),
            ("S.node", "fn S.node(s: S, t: u32) -> Node { if t > 9 { Node.App(t, t) } else { .Nil } }"),
        ];
        let mut known: Known = texts.iter().map(|(n, t)| (n.to_string(), Ok(t.to_string()))).collect();
        known.insert("Vec".into(), Err("missing".into()));
        let ask = |known: &Known, s: &str| {
            let mut known = known.clone();
            loop {
                match find(blood::settle, "f", &format!("fn f{s}"), &mut known).0 {
                    Found::Open(why) if why.contains("needs a definition") || why.contains("reading ") => panic!("{s}: {why}"),
                    other => match blood::read("f", &format!("fn f{s}"), &known) {
                        Err(e) if e.is::<blood::Needs>() => drop(known.insert(e.downcast::<blood::Needs>().unwrap().0, Err("missing".into()))),
                        _ => return other,
                    },
                }
            }
        };
        let needs = |all: &[&str]| Found::Proved(all.iter().map(|s| s.to_string()).collect());
        for (s, all) in [
            ("(a:u8)->u8 { a & 3 }", vec![]),
            ("(v:Vec<u8>, i:u64)->u8 { v[i] }", vec!["i < v.len()"]),
            // The alias stands for its words, and what one condition implies is left out.
            ("(v:Vec<u8>, i:u32)->u8 { let at = i.to_u64()\n v[at] & v[at] }", vec!["i.to_u64() < v.len()"]),
            ("(a:u8, b:u8)->u8 { a + b }", vec!["a <= 255 - b"]),
            ("(a:u8, b:u8)->u8 { (a - b) * 2 + 1 }", vec!["b <= a", "(a - b) <= 127"]),
            ("(a:u8)->u8 { let m = a\n m += 9\n m }", vec!["a <= 246"]),
            ("(a:u32, n:u32)->u32 { a >> n }", vec!["n < 32"]),
            // A condition that stands there stays.
            ("(a:u8, b:u8)->u8 requires b < 9 { a + b }", vec!["a <= 255 - b"]),
            ("(v:Vec<u8>, a:u64, b:u64)->u64 { v[a..b].len() }", vec!["a <= b", "b <= v.len()"]),
            ("(v:Vec<u8>, a:u64)->u64 { std.bytes.load_u64_le(v, a) }", vec!["v.len() >= 8", "a <= v.len() - 8"]),
            ("(mut v:Vec<u8>, i:u64) { v[i] = 3 }", vec!["i < v.len()"]),
            // Through a call, in the words of the caller.
            ("(s:S, a:u32)->u32 { s.at(a & LIMIT) }", vec!["(a & LIMIT).to_u64() < s.rows.len()"]),
            ("(a:u8)->u8 { low(a) }", vec!["a > 3"]),
            // The last turn of a loop, and a call in a condition.
            ("(v:Vec<u8>, n:u64) { for i in 0..n { let x = v[i] } }", vec!["(0 >= n || (n - 1) < v.len())"]),
            ("(v:Vec<u8>, n:u64) { let i: u64 = 0\n while i < n { let x = v[i]\n i += 1 } }", vec!["(0 >= n || (n - 1) < v.len())"]),
            ("(v:Vec<u8>, n:u8) { for i in 1..=n { let x = v[i.to_u64()] } }", vec!["(1 > n || n.to_u64() < v.len())"]),
            ("(v:Vec<u8>, i:u64)->u8 { v[i.wrapping_sub(1)] }", vec!["i.wrapping_sub(1) < v.len()"]),
            (
                "(v:Vec<u32>, h:u64)->u64 { let mask = v.len().wrapping_sub(1)\n let i = h & mask\n loop { if v[i] == 0 { return i }\n i = i.wrapping_add(1) & mask } }",
                vec!["v.len() > 0"],
            ),
            (
                "(v:Vec<u32>, h:u64)->u64 { let mask = v.len().wrapping_sub(1)\n let i = slot(h, mask)\n loop { if v[i] == 0 { return i }\n i = (i + 1) & mask } }",
                vec!["v.len() > 0"],
            ),
            // The names of a pattern: a part has a path, and what is inside a variant needs the pattern again.
            ("(v:Vec<u8>, p:(u64,u64))->u8 { let (a, b) = p\n v[a] & v[b] }", vec!["p.0 < v.len()", "p.1 < v.len()"]),
            ("(v:Vec<u8>, s:S)->u8 { let S { n, .. } = s\n v[n.to_u64()] }", vec!["s.n.to_u64() < v.len()"]),
            (
                "(s:S, t:u32)->u32 { let .App(_, e) = s.node(t) else { return t }\n s.rows[e.to_u64()] }",
                vec!["(!(s.node(t) is .App(_, e)) || e.to_u64() < s.rows.len())"],
            ),
            (
                "(s:S, x:Node)->u32 { if x is .App(a, _) && a > 3 { s.rows[a.to_u64()] } else { 0 } }",
                vec!["(!(x is .App(a, _)) || a <= 3 || a.to_u64() < s.rows.len())"],
            ),
            (
                "(s:S, x:Node, i:u64)->u32 { match x { .App(a, _) | .Var(a) => s.rows[a.to_u64()], _ => s.rows[i] } }",
                vec!["(!(x is .App(a, _) | .Var(a)) || a.to_u64() < s.rows.len())", "((x is .App(_, _) | .Var(_)) || i < s.rows.len())"],
            ),
            ("(s:S, x:Node, i:u64)->u32 { if x is .App(a, _) { a } else { s.rows[i] } }", vec!["(x is .App(_, _) || i < s.rows.len())"]),
            // The length of a slice follows from its bounds.
            ("(v:Vec<u8>, a:u64)->u64 { std.bytes.load_u64_le(v[a..20], 4) }", vec!["a <= 20", "20 <= v.len()", "(20 - a) >= 8", "4 <= (20 - a) - 8"]),
            // Only where the step runs. What both arms ask for needs no test.
            (
                "(v:Vec<u8>, i:u64, n:u8)->bool { i < 3 && v[i] > 2 || i >= 9 && v[i - 9] > n }",
                vec!["(i >= 3 || i < v.len())", "((i < 3 && v[i] > 2) || i < 9 || (i - 9) < v.len())"],
            ),
            ("(v:Vec<u8>, w:Vec<u8>, i:u64)->u8 { if i < 9 { v[i] } else { w[i - 9] } }", vec!["(i >= 9 || i < v.len())", "(i < 9 || (i - 9) < w.len())"]),
            ("(v:Vec<u8>, i:u64, b:bool)->u8 { let n: u8 = 0\n if b { n = 1 }\n v[i] & n }", vec!["i < v.len()"]),
            ("(v:Vec<u8>, i:u64, b:bool)->u8 { if b && i > 3 { return 0 }\n v[i] }", vec!["((b && i > 3) || i < v.len())"]),
            ("(s:S, t:u32, b:bool)->u32 { if !b { s.at(t) } else { 0 } }", vec!["(b || t.to_u64() < s.rows.len())"]),
            ("(v:Vec<u8>, n:u64)->u8 { let r: u8 = 0\n for i in 0..n { r = v[n] }\n r }", vec!["(0 >= n || n < v.len())"]),
        ] {
            assert_eq!(ask(&known, s), needs(&all), "{s}");
        }
        for s in [
            // The index comes from the data, or from a value that changed.
            "(v:Vec<u64>, i:u64)->u64 requires i < v.len() { v[v[i] & 7] + v[v[v[i] & 7] & 3] }",
            "(v:Vec<u8>, i:u64)->u8 { let v = v\n let j = i\n j = j & 7\n v[j] }",
            "(m:Map<u8,u8>, k:u8)->u8 { (m.lookup(k) ?? 0) + 1 }",
            // This traps for every input.
            "(a:u8)->u8 { 3u8 - 4u8 }",
        ] {
            assert!(!matches!(ask(&known, s), Found::Proved(all) if all.is_empty()), "{s}");
        }
        assert!(matches!(ask(&known, "(m:Map<u8,u8>, k:u8)->u8 { (m.lookup(k) ?? 0) + 1 }"), Found::Open(_)));
        assert!(matches!(ask(&known, "(v:Vec<u8>, i:u64)->u8 { let j = i\n j = j & 7\n v[j] }"), Found::Open(_)));
        assert!(matches!(ask(&known, "(a:u8)->u8 { 3u8 - 4u8 }"), Found::Open(_)));
        // In a condition this name would mean the parameter.
        assert!(matches!(ask(&known, "(s:S, x:Node, a:u32)->u32 { match x { .Var(a) => s.rows[a.to_u64()], _ => a } }"), Found::Open(_)));
        // The callers of a function get what it needs.
        let f = blood::read("S.at", texts[2].1, &known).unwrap();
        let text = amended(texts[2].1, &f, &["t.to_u64() < s.rows.len()".into()]);
        assert_eq!(text, "fn S.at(s: S, t: u32) -> u32 requires t.to_u64() < s.rows.len()\n{ s.rows[t.to_u64()] }");
        known.insert("S.at".into(), Ok(text));
        assert_eq!(ask(&known, "(s:S)->u32 { s.at(s.n) }"), needs(&["s.n.to_u64() < s.rows.len()"]));
        // After several clauses, what the function needs gets a clause of its own.
        let two = "fn S.at(s: S, t: u32) -> u32 requires t < 9 requires s.n < 9\n{ s.rows[t.to_u64()] }";
        let f = blood::read("S.at", two, &known).unwrap();
        let text = amended(two, &f, &["t.to_u64() < s.rows.len()".into()]);
        assert_eq!(text, "fn S.at(s: S, t: u32) -> u32 requires t < 9 requires s.n < 9\nrequires t.to_u64() < s.rows.len()\n{ s.rows[t.to_u64()] }");
        // A caller is told every clause, each in its own words, and has to meet them all.
        known.insert("S.at".into(), Ok(text));
        assert_eq!(ask(&known, "(s:S)->u32 { s.at(s.n) }"), needs(&["s.n < 9", "s.n.to_u64() < s.rows.len()"]));
        assert_eq!(ask(&known, "(s:S)->u32 requires s.n.to_u64() < s.rows.len() { s.at(s.n) }"), needs(&["s.n < 9"]));
    }
}
