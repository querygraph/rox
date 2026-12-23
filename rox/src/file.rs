//! One file of a crate, with its functions and what Rox marks in it.

use crate::Unavailable;
use crate::conditions::{as_module, libraries, settled};
use crate::krate::Crate;
use crate::rules::sha256;
use crate::source::{Function, Text, closing, functions, get, string, tokens, without_tests};
use serde_json::{Value, json};

pub struct File {
    pub name: String,
    pub plain: Text,
    /// The same length as `plain`, so that a place in one is the same place in the other.
    pub text: Text,
    starts: Vec<usize>,
    pub functions: Vec<Function>,
    /// Where each `struct` and `enum` with a derive begins and ends. A mark there is for the impls that it derives.
    pub types: Vec<(usize, usize)>,
}

impl File {
    pub fn new(name: &str, whole: &[char], of: &Crate) -> File {
        let plain = without_tests(whole);
        let brought = get(&of.files, &of.root).map(|root| libraries(root)).unwrap_or_default();
        let text = as_module(&settled(&plain, &of.features), name == of.root, &brought);
        let after_lines = text.iter().enumerate().filter(|(_, c)| **c == '\n').map(|(i, _)| i + 1);
        File { name: name.to_string(), starts: std::iter::once(0).chain(after_lines).collect(), functions: functions(&text), types: types(&text), plain, text }
    }

    pub fn line(&self, offset: usize) -> usize {
        self.starts.partition_point(|&start| start <= offset)
    }

    /// The index of the innermost function around an offset.
    pub fn owner(&self, offset: usize) -> Option<usize> {
        let around = |i: &usize| self.functions[*i].start <= offset && offset < self.functions[*i].end;
        (0..self.functions.len()).rev().filter(around).max_by_key(|&i| self.functions[i].start)
    }
}

fn types(text: &[char]) -> Vec<(usize, usize)> {
    let (items, mut found) = (tokens(text), vec![]);
    for i in 0..items.len() {
        if !(items[i].is_word() && items[i].is_in(&["struct", "enum"]) && items.get(i + 1).is_some_and(|t| t.is_word())) {
            continue;
        }
        let mut at = i;
        while at > 0 && items[at - 1].is_in(&["pub", ")", "(", "crate", "super", "in"]) {
            at -= 1;
        }
        let start = at;
        while at > 0 && items[at - 1].is("]") {
            let mut depth = 1;
            at -= 1;
            while at > 0 && depth > 0 {
                at -= 1;
                depth += i32::from(items[at].is("]")) - i32::from(items[at].is("["));
            }
            at = at.saturating_sub(1); // the `#`
            if items.get(at + 2).is_some_and(|t| t.is("derive")) {
                let end = (i..items.len()).find(|&j| items[j].is_in(&["{", ";"])).unwrap_or(items.len() - 1);
                let last = if items[end].is("{") { closing(&items, end) } else { end };
                found.push((items[start].start, items[last].end - 1));
                break;
            }
        }
    }
    found
}

/// The name of each function, with `#2` and so on after the first of that name.
pub fn ids(functions: &[Function]) -> Vec<String> {
    let named = |i: usize| {
        let name = &functions[i].name;
        let before = functions[..i].iter().filter(|f| f.name == *name).count();
        if before > 0 { format!("{name}#{}", before + 1) } else { name.clone() }
    };
    (0..functions.len()).map(named).collect()
}

/// The functions of one file, with their places in bytes. This proves nothing.
pub fn outline(of: &Crate, name: &str) -> Result<Value, Unavailable> {
    let text = get(&of.files, name).ok_or_else(|| Unavailable(format!("{name} isn't in this crate.")))?;
    let file = File::new(name, text, of);
    let mut bytes = vec![0];
    for c in text {
        bytes.push(bytes[bytes.len() - 1] + c.len_utf8());
    }
    let shown = |(f, id): (&Function, String)| {
        json!({"id": id, "name": f.last(), "shown": f.name, "bytes": [bytes[f.start], bytes[f.end]],
               "nameBytes": [bytes[f.name_at], bytes[f.name_at + f.last().chars().count()]]})
    };
    let mut files: Vec<&String> = of.texts().map(|(name, _)| name).collect();
    files.sort();
    files.dedup();
    Ok(json!({
        "format": "rox-functions-1", "proof": false, "source": sha256(string(text).as_bytes()),
        "functions": file.functions.iter().zip(ids(&file.functions)).map(shown).collect::<Vec<_>>(),
        "folder": of.folder.to_string_lossy(), "file": name, "files": files,
    }))
}
