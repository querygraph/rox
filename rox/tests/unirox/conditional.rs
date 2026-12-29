//! Controlled answers for a clause about normal returns. The separate
//! live test gets the claims, proofs and counterexample from Rat.
use super::{DATA, Path, Value, copy_files, env, fs, json};

pub(super) fn answer(bad: bool) -> (Value, Value) {
    let clause = if bad { "r != 10" } else { "r > n" };
    let mut row = json!({
        "name":"after_post","owner":"box","kind":"postcondition-if-returns","units":["after"],
        "source":{"file":"words/words.blood","line":4},
        "statement":format!("words.after: if the function returns normally, the result satisfies ensures {{ r => {clause} }}"),
        "given":["pub fn after(n: u32) -> u32"],
        "tools":["box","blood","antt","antt-core"],"checkers":["antt-new","antt-proved"],
        "verdict":"proved","theorem":"boxproof.checked_returned_after"
    });
    if bad {
        row["verdict"] = json!("refuted");
        row["theorem"] = json!("boxproof.checked_counter_returned_after");
        row["witness"] = json!({"inputs":{"n":"9"},"returned":{"result":"10"},"checked_by":["antt-new","antt-proved"]});
    }
    match env::var("ROX_TEST_CASE").as_deref() {
        Ok("unconditional") => row["statement"] = json!("words.after: returns and satisfies ensures { r => r > n }"),
        Ok("changed-assumption") => row["given"] = json!(["pub fn after(n: u32) -> u32", "n < 100"]),
        Ok("trap") => row["witness"]["traps"] = json!(true),
        Ok("pair") => row["witness"]["results"] = json!({"after":"10","specification":"9"}),
        Ok("no-value") => row["witness"]["returned"] = Value::Null,
        Ok("empty") => row["witness"]["returned"] = json!({}),
        Ok("blank") => row["witness"]["returned"] = json!({"result":" "}),
        Ok("one-kernel") => row["witness"]["checked_by"] = json!(["antt-new"]),
        _ => (),
    }
    let tools = json!([{"name":"box","sha256":"1".repeat(64)},{"name":"blood","sha256":"2".repeat(64)},
        {"name":"antt","sha256":"3".repeat(64)},{"name":"antt-core","sha256":"4".repeat(64)}]);
    (row, tools)
}

pub(super) fn exercise(tmp: &Path, invoke: &impl Fn(&[&str], &str, i32) -> Value, output: &impl Fn(&[&str], &str, i32) -> String) {
    let root = tmp.join("conditional");
    let fixture = Path::new(DATA).join("conditional");
    copy_files(&fixture, &root);
    copy_files(&fixture.join("words"), &root.join("words"));
    let check = ["check", "../conditional", "--json"];
    let good = invoke(&check, "", 0);
    assert_eq!(good["coverage"]["proved"], 1);
    let statement = &good["statements"][0];
    let rule = json!({"file":"rox.toml","function":"after_post","digest":statement["digest"],"contract":statement["contract"]});
    fs::write(root.join("approved.json"), json!({"format":"approved-rules-1","tool":"unirox","rules":[rule]}).to_string()).unwrap();
    let reviewed = ["check", "../conditional", "--require-reviewed", "../conditional/approved.json", "--json"];
    assert_eq!(invoke(&reviewed, "", 0)["review"]["approved"], 1);
    assert_eq!(invoke(&reviewed, "changed-assumption", 1)["review"]["claims"][0]["standing"], "changed");
    assert_eq!(invoke(&check, "unconditional", 2)["format"], "rox-claims-error-1");
    let file = root.join("words/words.blood");
    let original = fs::read_to_string(&file).unwrap();
    fs::write(&file, original.replace("r > n", "r != 10")).unwrap();
    let bad = invoke(&reviewed, "", 1);
    assert_eq!(bad["coverage"]["refuted"], 1);
    assert_eq!(bad["review"]["claims"][0]["standing"], "changed");
    let human = output(&["check", "../conditional"], "", 1);
    assert!(human.contains("Normal return and failed clause checked by antt-new, antt-proved"), "{human}");
    assert!(human.contains("at (n = 9). Box computed result = 10."), "{human}");
    let replay = invoke(&["replay", "../conditional", "--json"], "", 1);
    assert_eq!(replay["verdicts"], bad["verdicts"]);
    let work = rox::work::work(&bad.to_string()).unwrap();
    assert!(work["items"][0]["why"][0]["message"].as_str().unwrap().contains("Box computed result = 10."));
    let diff = rox::compare::compare(&good.to_string(), &bad.to_string()).unwrap();
    assert_eq!(diff.lost, 1);
    assert_eq!(diff.review.unwrap().len(), 1);
    let mut swapped = bad.clone();
    swapped["evidence"]["claims"][0]["witness"]["returned"]["result"] = json!("12");
    assert!(rox::work::work(&swapped.to_string()).is_err());
    for case in ["trap", "pair", "no-value", "empty", "blank", "one-kernel"] {
        let rejected = invoke(&check, case, 2);
        assert_eq!(rejected["format"], "rox-claims-error-1", "{case}");
        assert!(rejected.get("verdicts").is_none());
    }
    fs::write(&file, original).unwrap();
    assert_eq!(invoke(&reviewed, "", 0)["review"]["approved"], 1);
}
