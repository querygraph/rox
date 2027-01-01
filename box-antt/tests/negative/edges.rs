//! Deterministic differential check of the reader and the search circuit.
//! The seed, function and arguments in each failure reproduce the program.
use super::*;
use std::{collections::BTreeMap, fs, process::Command};

const SEED: u32 = 7901;
const FUNCTIONS: usize = 36;
struct Stream(u32);
impl Stream {
    fn pick<'a>(&mut self, choices: &'a [&str]) -> &'a str {
        self.0 = self.0.wrapping_mul(1664525).wrapping_add(1013904223);
        choices[((self.0 >> 8) as usize) % choices.len()]
    }

    fn expression(&mut self, depth: u8) -> String {
        if depth == 0 {
            return self.pick(&["x", "y", "x", "y", "1u8", "7u8", "255u8"]).into();
        }
        let left = self.expression(depth - 1);
        let right = self.expression(depth - 1);
        match self.pick(&["+", "-", "*", "<<", ">>", "&", "|", "^", "wrapping_add", "wrapping_sub", "wrapping_mul", "if"]) {
            "if" => format!("(if x < y {{ {left} }} else {{ {right} }})"),
            op if op.starts_with("wrapping") => format!("({left}.{op}({right}))"),
            op => format!("({left} {op} {right})"),
        }
    }
}

fn wire_value(body: &Expr, x: u64, y: u64) -> Option<u64> {
    let mut env = vec![(0, Tree::Word(Value::lit(8, x))), (1, Tree::Word(Value::lit(8, y)))];
    let r = eval(&mut Circuit::default(), &mut Library::default(), body, &mut env).unwrap();
    match r.safe.wire() {
        OFF => None,
        ON => {
            let bits = &r.value.word().unwrap().bits;
            assert_eq!(bits.len(), 8);
            assert!(bits.iter().all(|&b| b == OFF || b == ON));
            Some(bits.iter().rev().fold(0, |v, &b| 2 * v + b as u64))
        }
        _ => panic!("constant inputs must decide whether evaluation traps"),
    }
}

struct Batch {
    source: String,
    // A null result must be a VM trap. An assertion failure never qualifies.
    tests: BTreeMap<String, (String, Option<u64>)>,
}

fn generate() -> Batch {
    let mut rng = Stream(SEED);
    let mut batch = Batch { source: "namespace trials\n".into(), tests: BTreeMap::new() };
    for id in 0..FUNCTIONS {
        let name = format!("eval{id}");
        let a = rng.expression(2);
        let b = rng.expression(1);
        let body = match id % 4 {
            0 => a,
            1 => format!("if x < 255 && x + 1 < y {{ {a} }} else {{ {b} }}"),
            2 => format!("if y >= 8 || (x << y) == 0 {{ {b} }} else {{ {a} }}"),
            _ => format!("let tmp = {b}\n    tmp ^ {a}"),
        };
        let text = format!("pub fn {name}(x: u8, y: u8) -> u8 {{\n    {body}\n}}");
        let f = crate::blood::parse(&name, &text).unwrap_or_else(|e| panic!("seed {SEED} {text} {e:#}"));
        writeln!(batch.source, "\n{text}").unwrap();
        for (index, (x, y)) in [(0, 0), (255, 1), (1, 7), (128, 8), (254, 255), (3, 2)].into_iter().enumerate() {
            let result = crate::expr::run(&f.body, &mut vec![(0, x), (1, y)]);
            assert_eq!(result, wire_value(&f.body, x, y), "seed {SEED} {text} with {x}, {y}");
            let label = format!("case {id} {index}");
            let call = format!("{name}({x}, {y})");
            writeln!(batch.source, "test \"{label}\" {{ assert {call} == {} }}", result.unwrap_or(0)).unwrap();
            assert!(batch.tests.insert(format!("trials.{label}"), (format!("{text}\n{call}"), result)).is_none());
        }
    }
    assert!(batch.tests.values().any(|(_, r)| r.is_none()));
    assert!(batch.tests.values().any(|(_, r)| r.is_some()));
    batch
}

#[test]
fn generated_words_agree_with_the_circuit() {
    generate();
}

#[test]
#[ignore = "needs a real Blood compiler"]
fn generated_words_agree_with_the_vm() {
    let mut batch = generate();
    let folder = tempfile::tempdir().unwrap();
    fs::write(folder.path().join("package.blood"), "Package { name: \"trials\", version: \"0.0.1\", caps: [] }\n").unwrap();
    fs::write(folder.path().join("trials.blood"), &batch.source).unwrap();
    let output = Command::new(crate::blood_program())
        .current_dir(folder.path())
        .args(["test", "--engine", "vm", "--json"])
        .env("BLOOD_NO_VERDICT_CACHE", "1")
        .env("BLOOD_CALLS", "off")
        .output()
        .unwrap();
    let vm: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap_or_else(|e| panic!("{e} {}", String::from_utf8_lossy(&output.stderr)));
    assert_eq!(output.status.code(), Some(1), "{}", vm["diagnostics"]);
    assert_eq!(vm["requested_engine"], "vm", "{}", vm["diagnostics"]);
    assert_eq!(vm["executed"], batch.tests.len(), "{}", vm["diagnostics"]);
    assert_eq!(vm["omitted"], 0);
    let traps = batch.tests.values().filter(|(_, v)| v.is_none()).count();
    for test in vm["choices"].as_array().unwrap() {
        let name = test["name"].as_str().unwrap();
        let (source, result) = batch.tests.remove(name).unwrap_or_else(|| panic!("unexpected or repeated {name}"));
        let observed = &test["observation"];
        let agrees = if result.is_some() {
            observed["stop"] == "Complete"
        } else {
            observed["stop"] == "Failed" && matches!(observed["detail"].as_str(), Some("integer_overflow" | "shift_out_of_bounds"))
        };
        assert!(agrees, "seed {SEED} {source} expected {result:?} observed {observed}");
    }
    assert!(batch.tests.is_empty(), "missing observations {:?}", batch.tests.keys());
    assert_eq!(vm["failed"], traps);
    eprintln!("seed {SEED}, {FUNCTIONS} functions, {} returned and {traps} trapped", vm["passed"]);
}
