//! A small differential test on the *emitted* packing expressions. This
//! recognizes only widening, a chain of constant left shifts and OR. It
//! assumes the named operations mean what they say. It never certifies a
//! translation, rewrites a proof or contributes a verdict.
use super::{MIXED, Project, SHIFT, Value, files, fs};
use rox::rules::sha256;
use serde_json::json;
use std::path::Path;

fn shifts(mut term: &str, op: &str, input: &str) -> Option<u32> {
    let mut count = 0u32;
    while term != input {
        let (n, x) = term.strip_prefix(op)?.strip_suffix(')')?.split_once(' ')?;
        count = count.checked_add(n.parse().ok()?)?;
        if count >= 64 {
            return None;
        }
        term = x;
    }
    Some(count)
}

fn artifact(root: &Path, claim: &Value, suffix: &str) -> String {
    let paths: Vec<_> = claim["artifacts"].as_array().unwrap().iter().map(|p| p.as_str().unwrap()).filter(|p| p.ends_with(suffix)).collect();
    assert_eq!(paths.len(), 1, "expected one {suffix}");
    fs::read_to_string(root.join(paths[0])).unwrap()
}

// Compare what Lox wrote, what Rat supplied and what Box actually read.
// Only the original Word.antt predates signedness and domain reporting.
fn handoff(root: &Path, evidence: &Value, claim: &Value) {
    const ORIGINAL_WORD: &str = "3f7ddfea2fd4c6e0367899f0aa54e4219c44f781ca5016026333d923cac76756";
    let transferred = |source: &str, copy: &str| {
        let text = artifact(root, claim, &format!("lox/under/{source}"));
        assert!(text == artifact(root, claim, copy), "Box and Lox disagree on {source}");
        let name = source.rsplit('/').next().unwrap();
        let path = format!("supplied:under/{name}");
        assert!(claim["inputs"].as_array().unwrap().iter().any(|p| *p == path));
        let supplied = evidence["inputs"].as_array().unwrap().iter().find(|i| i["path"] == path).unwrap();
        assert_eq!(supplied["sha256"], sha256(text.as_bytes()));
        text
    };
    let raw = transferred("report.json", "/words.pair/lox.json");
    let report: Value = serde_json::from_str(&raw).unwrap();
    assert_eq!(report["status"], "model");
    for (source, copy) in [("src/Code.antt", "/words.pair/lox/Code.antt"), ("src/Word.antt", "/words.pair/src/CppWord.antt")] {
        assert_eq!(report["sha256"][source], sha256(transferred(source, copy).as_bytes()));
    }
    assert_eq!(report["units"].as_array().unwrap().len(), 1);
    let unit = &report["units"][0];
    assert_eq!(unit["source"], SHIFT);
    assert_eq!(unit["selected"], json!(["FK::under"]));
    let inputs = json!([{"path":"row","bits":32},{"path":"sub","bits":32}]);
    let mut binding = json!({"symbol":"FK::under","inputs":inputs});
    if report["sha256"]["src/Word.antt"] != ORIGINAL_WORD {
        for input in binding["inputs"].as_array_mut().unwrap() {
            input["signed"] = json!(false);
        }
        binding["output_signed"] = json!(false);
        binding["instances"] = json!([]);
        binding["domain"] = json!([]);
    }
    assert_eq!(unit["bindings"], json!([binding]));
    assert!(claim["given"].as_array().unwrap().iter().all(|s| !s.as_str().unwrap().starts_with("C++:")));
}

fn model(root: &Path, claim: &Value, suffix: &str, start: &str, end: &str) -> String {
    let code = artifact(root, claim, suffix);
    let lines: Vec<_> = code.lines().filter_map(|l| l.strip_prefix(start)).collect();
    assert_eq!(lines.len(), 1, "expected one {start}");
    lines[0].strip_suffix(end).expect("unexpected low word").to_owned()
}

fn pair(root: &Path, claim: &Value) -> [u32; 2] {
    let blood = model(root, claim, "/words.pair/src/Code.antt", "value_pair x0 x1 = (W.or64 ", " (W.cast32_64 x1))");
    let cpp = model(root, claim, "lox/under/src/Code.antt", "under arg0 arg1 = (or64 ", " (wide arg1))");
    [shifts(&blood, "(W.shl64_", "(W.cast32_64 x0)").unwrap(), shifts(&cpp, "(shl64_", "(wide arg0)").unwrap()]
}

fn assess(counts: [u32; 2], high: u32, low: u32) -> (bool, [bool; 2]) {
    let values = counts.map(|count| u64::from(high) << count | u64::from(low));
    // Independently read the high and low bytes, without a shift.
    let bytes = [high.to_be_bytes(), low.to_be_bytes()].concat();
    (values[0] == values[1], values.map(|v| v.to_be_bytes().as_slice() == bytes))
}

#[test]
fn only_interpret_the_packing_example() {
    let read = |x| shifts(x, "(shl64_", "(wide arg0)");
    assert_eq!(read("(shl64_16 (shl64_8 (wide arg0)))"), Some(24));
    for bad in ["(shl64_32 (wide arg1))", "(shr64_32 (wide arg0))", "(shl64_64 (wide arg0))", "(shl64_32 (wide arg0)"] {
        assert_eq!(read(bad), None);
    }
}

#[test]
#[ignore = "needs Rat claims, Box, Blood, Lox, FTLC and both AnTT kernels"]
fn packing_models() {
    let p = Project::new(MIXED);
    let original = files(&p.root);
    let check = |out, edited| {
        let mut args = vec!["check", "project", "--claim", "pair_is_under", "--out", out, "--json"];
        if edited {
            args.extend(["--overlay", "edited"]);
        }
        let report = p.command(&p.rox, &args, i32::from(edited));
        let row = &report["evidence"]["claims"][0];
        assert_eq!(row["verdict"], if edited { "refuted" } else { "proved" });
        handoff(&p.dir.join(out), &report["evidence"], row);
        pair(&p.dir.join(out), row)
    };
    let good = check("proofs", false);
    let saved = files(&p.dir.join("proofs"));
    p.overlay(SHIFT, |text| text.replace("<< 32", "<< 31"));
    let changed = check("variant", true);
    assert_eq!(good, [32, 32]);
    assert_eq!(changed, [32, 31]);
    assert_eq!(assess(changed, 1, 0), (false, [true, false]));
    // Give both models the very same faulty shift, in memory only.
    let faulty = [changed[1]; 2];
    for i in 0..32 {
        let bit = 1 << i;
        assert_eq!(assess(good, bit, 0), (true, [true, true]));
        assert_eq!(assess(good, 0, bit), (true, [true, true]));
        assert_eq!(assess(faulty, bit, 0), (true, [false, false]));
    }
    assert_eq!(files(&p.dir.join("proofs")), saved);
    assert_eq!(files(&p.root), original);
}
