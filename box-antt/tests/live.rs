//! Run explicitly with Blood 0.0.25 and the local Vox checker image.
//! See README.md. Nothing is written into the user's package.
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
    process::{Command, Output},
};

const BOX: &str = env!("CARGO_BIN_EXE_box-antt");

#[path = "negative/live.rs"]
mod negative;

fn execute(cmd: &mut Command, exit: i32) -> Output {
    let r = cmd.output().expect("starting command");
    assert_eq!(r.status.code(), Some(exit), "{cmd:?}\n{}\n{}", String::from_utf8_lossy(&r.stdout), String::from_utf8_lossy(&r.stderr));
    r
}

fn read(p: impl AsRef<Path>) -> Value {
    serde_json::from_slice(&fs::read(p).unwrap()).unwrap()
}
fn ox() -> Command {
    Command::new(env::var_os("ROX").unwrap_or_else(|| "rox".into()))
}
fn blood() -> Command {
    Command::new(box_antt::blood_program())
}

fn copy(tmp: &Path) -> PathBuf {
    let package = tmp.join("words");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "words.blood"] {
        fs::copy(Path::new("examples/words").join(name), package.join(name)).unwrap();
    }
    package
}

fn build(package: &Path, out: &Path, functions: &[&str], rc: i32) -> Value {
    build_within(package, out, functions, rc, None)
}

/// With more seconds for each run of a kernel than usual, where a large proof on a busy computer would otherwise get no answer.
fn build_within(package: &Path, out: &Path, functions: &[&str], rc: i32, seconds: Option<u32>) -> Value {
    let mut cmd = Command::new(BOX);
    cmd.arg("build").arg(package).arg("--out").arg(out).arg("--json");
    if let Some(seconds) = seconds {
        cmd.arg("--timeout").arg(seconds.to_string());
    }
    for name in functions {
        cmd.arg("--only").arg(name);
    }
    let r = execute(&mut cmd, rc);
    let report: Value = serde_json::from_slice(&r.stdout).unwrap();
    assert_eq!(report, read(out.join("report.json")));
    assert_eq!(report["verdicts"], read(out.join("verdicts.json")));
    report
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn all_embedded_clauses_and_both_kernels() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let out = tmp.path().join("good");
    let names = ["pair", "smaller", "next", "previous", "low", "cycle", "positive", "one_hot"];
    let r = build(&package, &out, &names, 0);
    assert_eq!(r["verdicts"]["functions"].as_array().unwrap().len(), names.len());
    for name in names {
        let def = format!("words.{name}");
        let claims = r["definitions"][&def]["claims"].as_array().unwrap();
        assert_eq!(claims.len(), 2);
        let log = fs::read_to_string(out.join(def).join("kernels.log")).unwrap();
        for which in ["new", "proved"] {
            assert_eq!(log.matches(&format!("kernel: {which}\n")).count(), 1);
        }
        for claim in claims {
            assert_eq!(claim["verdict"], "proved");
            assert!(log.contains(claim["theorem"].as_str().unwrap()));
        }
        assert_eq!(log.matches("axioms: none").count(), 2);
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn variable_shift_boundary_reproduces_in_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let file = package.join("words.blood");
    let source = fs::read_to_string(&file).unwrap();
    assert_eq!(source.matches("requires n < 8").count(), 1);
    fs::write(&file, source.replace("requires n < 8", "requires n <= 8")).unwrap();
    fs::write(
        package.join("wide.blood"),
        "namespace words
        pub fn wide(n: u32) -> u64 requires n < 64 ensures { r => r > 0 } { 1u64 << n }
        pub fn pick(x: u8, n: u8) -> u8 ensures { r => r <= 1 } { if n < 8 { (x >> n) & 1 } else { 0 } }
    ",
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("shift"), &["one_hot", "wide", "pick"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    assert_eq!(rows.iter().map(|r| r["verdict"].as_str().unwrap()).collect::<Vec<_>>(), ["refuted", "proved", "proved"]);
    let safety = &report["definitions"]["words.one_hot"]["claims"][0];
    assert_eq!(safety["theorem"], "boxproof.checked_counter_safe_one_hot");
    let n = safety["counterexample"]["n"].as_str().unwrap().parse::<u8>().unwrap();
    assert_eq!(n, 8);
    fs::write(package.join("test.blood"), format!("namespace words\ntest \"Shift boundary\" {{ assert one_hot({n}) == 0 }}\n")).unwrap();
    let mut cmd = blood();
    let vm = execute(cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", "Shift boundary"]), 1);
    let result: Value = serde_json::from_slice(&vm.stdout).unwrap();
    let observation = &result["choices"][0]["observation"];
    assert_eq!(observation["ran"], 1);
    assert_eq!(observation["detail"], "shift_out_of_bounds");
}

#[test]
#[ignore = "uses Blood, Docker, the pinned AnTT image and Rox"]
fn lost_guarantee_is_visible_in_rox_and_in_blood() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let good = tmp.path().join("good");
    let bad = tmp.path().join("bad");
    let file = package.join("words.blood");
    let before = fs::read_to_string(&file).unwrap();
    let after = before.replace("<< 32", "<< 31");
    assert_ne!(before, after);
    let vm = |status: i32, witness: &str| {
        let run = tempfile::tempdir().unwrap();
        let package = copy(run.path());
        if status == 1 {
            fs::write(package.join("words.blood"), &after).unwrap();
        }
        fs::write(package.join("test.blood"), witness).unwrap();
        let store = tempfile::tempdir().unwrap();
        let mut cmd = blood();
        let j: Value =
            serde_json::from_slice(&execute(cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "profile", "--prove", "."]), 0).stdout)
                .unwrap();
        let pair = j["defs"].as_array().unwrap().iter().find(|d| d["name"] == "words.pair").unwrap();
        assert_eq!(pair["proved"], 2);
        assert_eq!(pair["checked"], 0);
        let mut cmd = blood();
        let tested = execute(cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box witness"]), status);
        let check: Value = serde_json::from_slice(&tested.stdout).unwrap();
        let result = &check["choices"][0]["observation"];
        assert_eq!(result["ran"], 1);
        assert_eq!(result["detail"], if status == 0 { "" } else { "ensures_violation" });
    };
    let base = build(&package, &good, &["pair"], 0);
    assert_eq!(base["verdicts"], serde_json::from_str::<Value>(include_str!("reports/pair.json")).unwrap());
    execute(Command::new(BOX).arg("verify").arg(&package).arg(&good).args(["--only", "pair"]), 0);
    fs::write(&file, &after).unwrap();
    let r = build(&package, &bad, &["words.pair"], 1);
    assert_eq!(r["verdicts"], serde_json::from_str::<Value>(include_str!("reports/shift31.json")).unwrap());
    let counter = &r["definitions"]["words.pair"]["claims"][1]["counterexample"];
    let arg = |key: &str| counter[key].as_str().unwrap().parse::<u32>().unwrap();
    let (a, b) = (arg("a"), arg("b"));
    assert_ne!((u64::from(a) << 31) | u64::from(b), (u64::from(a) << 32) | u64::from(b));
    let witness = format!("namespace words\ntest \"Box witness\" {{ assert pair({a}, {b}) >> 32 == {a} }}\n");
    vm(0, &witness);
    vm(1, &witness);
    let check = execute(ox().arg("compare").arg(good.join("verdicts.json")).arg(bad.join("verdicts.json")), 1);
    let comparison: Value = serde_json::from_slice(&check.stdout).unwrap();
    assert_eq!(comparison["lost"], 2); // the result guarantee and the whole function
    let work = execute(ox().arg("work").arg(bad.join("verdicts.json")), 0);
    let list: Value = serde_json::from_slice(&work.stdout).unwrap();
    assert_eq!(list["items"][0]["verdict"], "refuted");
    assert_eq!(list["items"][0]["preserve"][0]["verdict"], "proved");
    execute(Command::new(BOX).arg("verify").arg(&package).arg(&good).args(["--only", "pair"]), 2);
    fs::write(&file, before).unwrap();
    fs::write(good.join("words.pair/src/Code.antt"), "changed").unwrap();
    execute(Command::new(BOX).arg("verify").arg(&package).arg(&good).args(["--only", "pair"]), 2);
    execute(Command::new(BOX).arg("build").arg(package).args(["--only", "pair", "--out"]).arg(good), 2);
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn a_refused_proof_preserves_only_the_embedded_claims() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let spec = Path::new("examples/blean/Pair.antt");
    let attempt = |proof: &Path, rc: i32| {
        let r = execute(Command::new(BOX).arg("verdicts").arg(&package).args(["--only", "pair", "--spec"]).arg(spec).arg("--proof").arg(proof), rc);
        let j: Value = serde_json::from_slice(&r.stdout).unwrap();
        let row = &j["functions"][0];
        assert_eq!(row["verdict"], if rc == 0 { "proved" } else { "partial" });
        assert_eq!(row["asked"][0]["verdict"], "proved");
        assert_eq!(row["asked"][1]["verdict"], "proved");
        assert_eq!(row["asked"][2]["verdict"], if rc == 0 { "proved" } else { "open" });
    };
    attempt(Path::new("examples/blean/Proof.antt"), 0);
    let proof = tmp.path().join("Proof.antt");
    for body in [
        "pub proof_pair : Goals.Goal_exact_pair\nproof_pair = ?",
        "pub axiom proof_pair : Goals.Goal_exact_pair",
        "pub proof_pair : Goals.Goal_exact_pair\nproof_pair a b = Word.same",
    ] {
        fs::write(&proof, format!("use boxproof.Goals\nuse boxproof.Word\n{body}\n")).unwrap();
        attempt(&proof, 1);
    }
}

#[test]
#[ignore = "uses Blood and Docker"]
fn mixed_coverage_never_hides_the_unsupported_selection() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(package.join("other.blood"), "namespace words\npub fn length(s:str)->str { s.trim() }\n").unwrap();
    let j = build(&package, &tmp.path().join("mixed"), &["pair", "length"], 2);
    let rows = j["verdicts"]["functions"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0]["verdict"], "unknown");
    assert_eq!(rows[1]["verdict"], "proved");
    let missing = execute(Command::new(BOX).arg("verdicts").arg(package).args(["--only", "absent"]), 2);
    assert!(missing.stdout.is_empty());
}

/// The kernels prove each contract, and Blood's own VM keeps it on every input that the test tries.
/// Without its guard `step` breaks the contract of `less`, in both.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn calls_constants_and_statements_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("calls");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "calls.blood"] {
        fs::copy(Path::new("examples/calls").join(name), package.join(name)).unwrap();
    }
    let names = ["slot", "hex", "less", "step", "clamp", "triple"];
    let report = build(&package, &tmp.path().join("good"), &names, 0);
    let row = |report: &Value, name: &str| report["verdicts"]["functions"].as_array().unwrap().iter().find(|r| r["function"] == name).unwrap().clone();
    assert_eq!(row(&report, "calls.slot")["given"][1], "calls.SLOTS: const SLOTS: u64 = 1 << 12");
    assert_eq!(read(tmp.path().join("good/calls.step/definition.json"))["uses"][0]["name"], "calls.less");

    let vm = |test: &str, status: i32| {
        fs::write(package.join("test.blood"), format!("namespace calls\ntest \"Box calls\" {{\n{test}\n}}\n")).unwrap();
        let mut cmd = blood();
        let store = tempfile::tempdir().unwrap();
        cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box calls"]);
        let result: Value = serde_json::from_slice(&execute(&mut cmd, status).stdout).unwrap();
        fs::remove_file(package.join("test.blood")).unwrap();
        assert_eq!(result["choices"][0]["observation"]["ran"], 1);
        result["choices"][0]["observation"]["detail"].clone()
    };
    vm(
        "for i in 0..=255 {
            let c = i.to_u8()
            if (c >= 48 && c <= 57) || (c >= 97 && c <= 102) { assert hex(c) < 16 }
            for j in 0..=255 { assert clamp(c, j.to_u8()) == (if c < j.to_u8() { c } else { j.to_u8() }) }
            let n = i.to_u32() * 16843009
            assert slot(n, ~n) == ((n.to_u64() ^ ((~n).to_u64() * 61)) % 4096)
            assert step(n) == (if n == 0 { 0 } else { n - 1 })
            assert triple(n) == n.to_u64() + n.to_u64() + n.to_u64()
        }",
        0,
    );

    let file = package.join("calls.blood");
    let source = fs::read_to_string(&file).unwrap();
    fs::write(&file, source.replace("    if n == 0 { return 0 }\n", "")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &["step", "less"], 1);
    assert_eq!(row(&report, "calls.less")["verdict"], "proved");
    let safety = &report["definitions"]["calls.step"]["claims"][0];
    assert_eq!((&safety["verdict"], &safety["counterexample"]["n"]), (&"refuted".into(), &"0".into()));
    let detail = vm("assert step(0) == 0", 1).to_string();
    assert!(detail.to_lowercase().contains("requires"), "{detail}");
}

/// Structs, tuples and enums, with a false contract whose counterexample is a variant.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn shapes_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("shapes");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "shapes.blood"] {
        fs::copy(Path::new("examples/shapes").join(name), package.join(name)).unwrap();
    }
    let names = ["shapes.largest", "shapes.Row.used", "shapes.ordered", "shapes.Row.swapped", "shapes.twice", "shapes.Table.room"];
    let report = build(&package, &tmp.path().join("good"), &names, 0);
    assert_eq!(report["verdicts"]["functions"].as_array().unwrap().len(), names.len());
    // The type is part of what the contract means, and a field that isn't read is in no theorem.
    let row = report["verdicts"]["functions"].as_array().unwrap().iter().find(|r| r["function"] == "shapes.largest").unwrap();
    assert!(row["given"].as_array().unwrap().iter().any(|g| g.as_str().unwrap().starts_with("shapes.Node: pub enum Node")));
    let goals = fs::read_to_string(tmp.path().join("good/shapes.Table.room/src/Goals.antt")).unwrap();
    assert!(goals.contains("(x1 : W.W32)") && !goals.contains("x2"));

    let vm = |test: &str, status: i32| {
        fs::write(package.join("test.blood"), format!("namespace shapes\ntest \"Box shapes\" {{\n{test}\n}}\n")).unwrap();
        let mut cmd = blood();
        let store = tempfile::tempdir().unwrap();
        cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box shapes"]);
        let result: Value = serde_json::from_slice(&execute(&mut cmd, status).stdout).unwrap();
        fs::remove_file(package.join("test.blood")).unwrap();
        assert_eq!(result["choices"][0]["observation"]["ran"], 1);
        result["choices"][0]["observation"]["detail"].to_string()
    };
    vm(
        "for i in 0..=255 {
            let a = i.to_u32() * 16843009
            let b = ~a ^ 77
            assert largest(.App(a, b)) == std.num.max(a, b)
            assert largest(.Var(a)) == a && largest(.Unit) == 0
            for n in [Node.App(a, b), Node.Pair { left: a, right: b }, Node.Unit] {
                let r = Row { node: n, size: a, uses: i.to_u8() }
                assert twice(r)
                assert r.used().uses == (if i == 255 { 255 } else { i.to_u8() + 1 })
            }
            assert Table { top: a }.room(b) == (if a >= b { .None } else { .Some(b - a) })
            assert ordered(a, b) == ordered(b, a)
        }",
        0,
    );

    // Return the other part of an application.
    let file = package.join("shapes.blood");
    let source = fs::read_to_string(&file).unwrap();
    assert!(source.contains(".App(a, b) if a > b => a,"));
    fs::write(&file, source.replace(".App(a, b) if a > b => a,", ".App(a, b) if a > b => b,")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &["shapes.largest"], 1);
    let claims = &report["definitions"]["shapes.largest"]["claims"];
    assert_eq!((claims[0]["verdict"].as_str(), claims[1]["verdict"].as_str()), (Some("proved"), Some("refuted")));
    let witness = &claims[1]["counterexample"];
    assert_eq!(witness["n"], ".App");
    assert_eq!(witness.as_object().unwrap().len(), 3, "only the fields of the variant: {witness}");
    let [a, b] = ["n.App.0", "n.App.1"].map(|k| witness[k].as_str().unwrap().to_owned());
    let detail = vm(&format!("assert largest(.App({a}, {b})) == 0"), 1);
    assert!(detail.to_lowercase().contains("ensures"), "{detail}");
}

/// Reads with bounds, and what a counterexample says about the elements.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn tables_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("tables");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "tables.blood"] {
        fs::copy(Path::new("examples/tables").join(name), package.join(name)).unwrap();
    }
    let report = build(
        &package,
        &tmp.path().join("good"),
        &[
            "tables.Store.node",
            "tables.Store.first",
            "tables.Store.size",
            "tables.Store.last",
            "tables.Store.add",
            "tables.Store.resize",
            "tables.zeros",
            "tables.Store.near",
            "tables.clean",
            "tables.rest",
            "tables.Cache.put",
            "tables.Meter.spend",
            "tables.Meter.run",
            "tables.lower",
            "tables.slot",
            "tables.same",
            "tables.has",
        ],
        0,
    );
    for row in report["verdicts"]["functions"].as_array().unwrap() {
        let given = row["given"].as_array().unwrap();
        // No length of an array is assumed, and none where the claim needs none.
        let name = row["function"].as_str().unwrap();
        let array = ["tables.Cache.put", "tables.Meter.spend", "tables.Meter.run", "tables.lower", "tables.same", "tables.has"].contains(&name);
        assert_eq!(given.iter().any(|g| g == "a slice or Vec has fewer than 2^48 elements"), !array, "{row}");
    }
    let vm = |test: &str, status: i32| {
        fs::write(package.join("test.blood"), format!("namespace tables\ntest \"Box tables\" {{\n{test}\n}}\n")).unwrap();
        let mut cmd = blood();
        let store = tempfile::tempdir().unwrap();
        cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box tables"]);
        let result: Value = serde_json::from_slice(&execute(&mut cmd, status).stdout).unwrap();
        fs::remove_file(package.join("test.blood")).unwrap();
        assert_eq!(result["choices"][0]["observation"]["ran"], 1);
        result["choices"][0]["observation"]["detail"].to_string()
    };
    vm(
        "let s = Store { rows: [Row { node: .Leaf(7), size: 1 }, Row { node: .Join(5, 6), size: 2 }], lists: [[], [3, 4]] }
        assert s.first(0) == 0 && s.first(1) == 5
        assert s.size(1) == 2 && s.size(2) == 0
        assert s.last(0) == .None && s.last(1) == .Some(4) && s.last(2) == .None
        assert s.add(.Leaf(9)) == 2 && s.rows.len() == 3 && s.rows[2] == Row { node: .Leaf(9), size: 1 }
        assert s.resize(0, 1, 8) == 2 && s.size(0) == 8 && s.size(1) == 2
        assert zeros(3).len() == 3 && zeros(0).is_empty()
        let ids: Map<u32, u64> = Map.new()
        ids.insert(8, 1)
        ids.insert(9, 5)
        assert s.near(ids, 8) == s.size(1) && s.near(ids, 9) == 0 && s.near(ids, 1) == 0
        let c = Cache { used: 4294967295 }
        assert c.put(6) == 0 && c.put(10) == 6 && c.keys[2] == 10 && c.used == 1
        assert clean([0, 0]) && clean([]) && !clean([0, 1])
        assert rest([1, 2, 3], 1, .None) == 2 && rest([1, 2, 3], 1, .Some(2)) == 0 && rest([1, 2, 3], 1, .Some(3)) == 0
        let m = Meter {}
        assert m.spend(100) && m.left == 0 && !m.spend(1) && m.left == -1
        let w = Meter { last: 8 }
        assert w.run(0) == 8 && w.last == 9 && w.left == 0 && w.run(1) == 3 && w.last == 10
        assert lower(5, -7) == -2 && lower(0, -2147483648) == -2147483648
        assert slot([], 5) == 0 && slot([4, 5, 6], 5) == 6
        assert same([1, 2, 3, 4, 5, 6, 7, 8, 1, 0, 3, 0, 0, 0, 0, 8], 8) == 133
        assert has([3, 15], 5) && !has([3, 15], 6) && !has([], 0)",
        0,
    );

    let file = package.join("tables.blood");
    let source = fs::read_to_string(&file).unwrap();
    // Forget the bound, and then return the wrong part.
    fs::write(&file, source.replace("{ return 0 }\n", "{ }\n").replace("    if t.to_u64() >= s.rows.len() { }\n", "")).unwrap();
    let report = build(&package, &tmp.path().join("bound"), &["tables.Store.size"], 1);
    let claim = &report["definitions"]["tables.Store.size"]["claims"][0];
    assert_eq!((claim["verdict"].as_str(), claim["counterexample"]["s.rows.len()"].as_str()), (Some("refuted"), Some("0")));
    let detail = vm("assert Store {}.size(0) == 0", 1);
    assert!(detail.contains("bounds"), "{detail}");

    // One place too few for the last key.
    fs::write(&file, source.replace("keys: [u32; 4] = [0; 4]", "keys: [u32; 3] = [0; 3]")).unwrap();
    let report = build(&package, &tmp.path().join("array"), &["tables.Cache.put"], 1);
    let claim = &report["definitions"]["tables.Cache.put"]["claims"][0];
    assert_eq!(claim["verdict"], "refuted");
    let key = claim["counterexample"]["key"].as_str().unwrap();
    let detail = vm(&format!("let c = Cache {{}}\nassert c.put({key}) == 0"), 1);
    assert!(detail.contains("bounds"), "{detail}");

    // Without the bound the block of `defer` traps.
    fs::write(&file, source.replace("    requires m.last < 1000\n", "")).unwrap();
    let report = build(&package, &tmp.path().join("defer"), &["tables.Meter.run"], 1);
    assert_ne!(report["definitions"]["tables.Meter.run"]["claims"][0]["verdict"], "proved");
    let detail = vm("let m = Meter { last: 4294967295 }\nassert m.run(0) == 0", 1);
    assert!(detail.contains("overflow"), "{detail}");

    // The sign of a counterexample is the one that Blood reads.
    fs::write(&file, source.replace("requires a >= 0 && by < 0", "requires by < 0")).unwrap();
    let report = build(&package, &tmp.path().join("sign"), &["tables.lower"], 1);
    let claim = &report["definitions"]["tables.lower"]["claims"][0];
    assert_eq!(claim["verdict"], "refuted");
    let [a, by] = ["a", "by"].map(|n| claim["counterexample"][n].as_str().unwrap());
    assert!(a.starts_with('-') && by.starts_with('-'), "{claim}");
    let detail = vm(&format!("assert lower({a}, {by}) == 0"), 1);
    assert!(detail.contains("overflow"), "{detail}");

    // One place too far.
    fs::write(&file, source.replace("requires at <= 8", "requires at <= 9")).unwrap();
    let report = build(&package, &tmp.path().join("lanes"), &["tables.same"], 1);
    let claim = &report["definitions"]["tables.same"]["claims"][0];
    // The mask is a value that Box leaves open, so it gives no counterexample.
    assert!(claim["error"].as_str().is_some_and(|e| e.contains("leaves open")), "{claim}");
    let detail = vm("assert same([0; 16], 9) == 0", 1);
    assert!(detail.contains("bounds"), "{detail}");

    fs::write(&file, source.replace(".Join(a, _) { a } else { t }", ".Leaf(a) { a } else { t }")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &["tables.Store.first"], 1);
    let claims = &report["definitions"]["tables.Store.first"]["claims"];
    assert_eq!((claims[0]["verdict"].as_str(), claims[1]["verdict"].as_str()), (Some("proved"), Some("refuted")));
    let witness = &claims[1]["counterexample"];
    let t = witness["t"].as_str().unwrap();
    assert_eq!(witness[format!("s.rows[{t}].node")], ".Leaf");
    let leaf = witness[format!("s.rows[{t}].node.Leaf.0")].as_str().unwrap();
    assert_eq!(t, "0", "the test builds one row");
    let detail = vm(&format!("assert Store {{ rows: [Row {{ node: .Leaf({leaf}), size: 0 }}] }}.first(0) == {leaf}"), 1);
    assert!(detail.to_lowercase().contains("ensures"), "{detail}");
}

/// `mut` parameters and failures, against the VM on both sides of each limit.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn effects_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("effects");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "effects.blood"] {
        fs::copy(Path::new("examples/effects").join(name), package.join(name)).unwrap();
    }
    let names = ["effects.Meter.take", "effects.Meter.reset", "effects.Meter.pair", "effects.Meter.always", "effects.Tank.fill"];
    build(&package, &tmp.path().join("good"), &names, 0);
    let vm = |test: &str, status: i32| {
        fs::write(package.join("test.blood"), format!("namespace effects\ntest \"Box effects\" {{\n{test}\n}}\n")).unwrap();
        let mut cmd = blood();
        let store = tempfile::tempdir().unwrap();
        cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box effects"]);
        let result: Value = serde_json::from_slice(&execute(&mut cmd, status).stdout).unwrap();
        fs::remove_file(package.join("test.blood")).unwrap();
        assert_eq!(result["choices"][0]["observation"]["ran"], 1);
        result["choices"][0]["observation"]["detail"].to_string()
    };
    vm(
        "let m = Meter { used: 60 }
        assert (m.take(41) ?? 7) == 7 && m.used == 60 && m.calls == 1
        assert (m.take(40) ?? 7) == 60 && m.used == 100 && m.calls == 2
        assert m.always(30) == 0 && m.used == 30 && m.calls == 4
        let r = m.pair(50, 21) ?? (7, 7)
        assert r.0 == 7 && m.used == 80 && m.calls == 6
        m.reset()
        assert m == Meter { calls: 6 }
        let t = Tank { level: 999999 }
        assert (t.fill(2) ?? 7) == 7 && t.level == 999999
        assert (t.fill(1) ?? 7) == 999999 && t.level == 1000000",
        0,
    );

    // The first operand has run when `?` leaves in the second one, so its overflow counts.
    let file = package.join("effects.blood");
    let source = fs::read_to_string(&file).unwrap();
    let late = "\npub fn late(x: Option<u8>, n: u8) -> Option<u8>\n    requires x is .None\n{\n    .Some((n + 1) & x?)\n}\n";
    fs::write(&file, format!("{source}{late}")).unwrap();
    let report = build(&package, &tmp.path().join("late"), &["effects.late"], 1);
    assert_eq!(report["definitions"]["effects.late"]["claims"][0]["counterexample"]["n"], "255");
    assert!(vm("assert late(.None, 255) is .None", 1).to_lowercase().contains("overflow"));
    vm("assert late(.None, 254) is .None", 0);
    fs::write(&file, source).unwrap();

    // Count the room before the check. Then a failure changes the meter, and the result can pass the limit.
    let file = package.join("effects.blood");
    let source = fs::read_to_string(&file).unwrap();
    let check = "    if size > m.limit - m.used { fail .Full }\n";
    assert!(source.contains(check));
    fs::write(&file, source.replace(check, "")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &["effects.Meter.take"], 1);
    let claims = report["definitions"]["effects.Meter.take"]["claims"].as_array().unwrap();
    let witness = claims.iter().find(|c| c["verdict"] == "refuted").map(|c| &c["counterexample"]).unwrap();
    let at = |name: &str| witness[name].as_str().unwrap_or("0").to_owned();
    let meter = format!("Meter {{ used: {}, limit: {}, calls: {} }}", at("m.used"), at("m.limit"), at("m.calls"));
    let detail = vm(&format!("let m = {meter}\nlet r = m.take({}) ?? 7\nassert r == r", at("size")), 1).to_lowercase();
    assert!(detail.contains("ensures") || detail.contains("overflow"), "{detail}");
}

/// Loops, with the kernels' checks at the start and after a turn, against runs in the VM.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn turns_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("turns");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "turns.blood"] {
        fs::copy(Path::new("examples/turns").join(name), package.join(name)).unwrap();
    }
    let report = build(
        &package,
        &tmp.path().join("good"),
        &["turns.find", "turns.count", "turns.Cursor.skip", "turns.climb", "turns.repeated", "turns.digit", "turns.named"],
        0,
    );
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    let count = rows.iter().find(|r| r["function"] == "turns.count").unwrap().to_string();
    assert!(count.contains("n <= y") && count.contains("whenever it returns") && !count.contains("returns and satisfies"), "{count}");
    let vm = |test: &str, status: i32| {
        fs::write(package.join("test.blood"), format!("namespace turns\ntest \"Box turns\" {{\n{test}\n}}\n")).unwrap();
        let mut cmd = blood();
        let store = tempfile::tempdir().unwrap();
        cmd.current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "Box turns"]);
        let result: Value = serde_json::from_slice(&execute(&mut cmd, status).stdout).unwrap();
        fs::remove_file(package.join("test.blood")).unwrap();
        assert_eq!(result["choices"][0]["observation"]["ran"], 1);
        result["choices"][0]["observation"]["detail"].to_string()
    };
    vm(
        "let v: Vec<u8> = [7, 8, 8]
        assert (find(v, 8) ?? 9) == 1 && find(v, 9) is .None
        assert count(v, 8) == 2 && count([], 8) == 0 && repeated(v, 8) && !repeated(v, 7)
        let text: Vec<u8> = [' ', ' ', 'a']
        let c = Cursor {}
        c.skip(text)
        assert c.at == 2
        c.at = 3
        c.skip(text)
        assert c.at == 3
        assert climb(10, 4) == 12 && climb(10, 0) == 0 && climb(0, 0) == 0
        assert digit(37) == 7 && digit(9) == 9 && digit(250) == 0
        let row: Vec<u32> = [0, 1, 2, 3, 4, 5, 6, 70, 8, 9]
        assert named(row, 37) == \"digit 7 is 70\"",
        0,
    );

    // Look one too far. The state that breaks this is no input, so the claims stay open.
    let file = package.join("turns.blood");
    let source = fs::read_to_string(&file).unwrap();
    assert!(source.contains("while c.at < text.len()"));
    fs::write(&file, source.replace("while c.at < text.len()", "while c.at <= text.len()")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &["turns.Cursor.skip"], 1);
    let claims = report["verdicts"]["functions"].to_string();
    assert!(!claims.contains("\"proved\"") && !claims.contains("\"refuted\"") && claims.contains("no invariant"), "{claims}");
    vm("let text: Vec<u8> = [' ']\nlet c = Cursor {}\nc.skip(text)", 1);
}

/// Box proposes a `requires`. With it Blood still accepts the package, and the kernels prove what they refuted before.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn a_proposed_condition_gives_a_proof() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("words");
    fs::create_dir(&package).unwrap();
    fs::write(package.join("package.blood"), fs::read_to_string("examples/words/package.blood").unwrap()).unwrap();
    let source = "namespace words

pub struct Rows { ids: Vec<u32>, more: Vec<u32> }

pub struct Ids { plain: u64, dense: Vec<u32>, sparse: Map<u64, u32> }

pub fn Ids.lookup(t: Ids, id: u64) -> u32 {
    if id < t.plain { return id.to_u32() }
    let hit = if id < t.dense.len() { t.dense[id] } else { 4294967295 }
    if hit != 4294967295 || t.sparse.is_empty() { return hit }
    t.sparse.lookup(id) ?? 4294967295
}

pub fn Ids.set(mut t: Ids, id: u64, value: u32) -> bool {
    if t.lookup(id) != 4294967295 { return false }
    if id < t.dense.len() { t.dense[id] = value }
    else if id < t.dense.len() + 4096 {
        while t.dense.len() < id { t.dense.push(4294967295) }
        t.dense.push(value)
    } else { t.sparse.insert(id, value) }
    true
}

pub fn Rows.at(r: Rows, i: u64) -> u32
{
    if i < 4 { r.ids[i] } else { r.more[i - 4] }
}

pub fn Rows.first(r: Rows, n: u32) -> u32
{
    r.at((n & 3).to_u64())
}

pub fn Rows.place(rows: Rows, hash: u64) -> u64
{
    let mask = rows.ids.len() - 1
    let i = (hash.wrapping_mul(11400714819323198485) >> 5) & mask
    while rows.ids[i] != 0 {
        if rows.ids[i] == 7 { return i }
        i = (i + 1) & mask
    }
    i
}

pub fn Rows.find(r: Rows, hash: u64) -> u32
{
    r.ids[r.place(hash)]
}

pub enum Term { App(u32, u32), Var(u32), Nil }

pub fn Rows.term(r: Rows, t: u32) -> Term {
    if t > 9 { Term.App(t & 7, t) } else if t > 3 { Term.Var(t) } else { Term.Nil }
}

pub fn Rows.argument(r: Rows, t: u32) -> u32
{
    let .App(_, e) = r.term(t) else { return t }
    r.ids[e.to_u64()]
}

pub fn Rows.either(r: Rows, t: Term, i: u64) -> u32
{
    match t {
        .App(a, _) | .Var(a) => r.ids[a.to_u64()],
        _ => r.more[i],
    }
}

pub fn Rows.both(r: Rows, p: (u64, u64)) -> u32
{
    let (a, b) = p
    r.ids[a] & r.more[b]
}

pub fn Rows.chosen(r: Rows, n: u64, i: u64, most: u32) -> u32
{
    if i >= n { return 0 }
    let d = r.ids[i]
    if d == 0 || d > most { return 0 }
    r.more[(d - 1).to_u64()]
}
";
    let file = package.join("words.blood");
    fs::write(&file, source).unwrap();
    let names = ["words.Rows.at", "words.Rows.first"];
    let before = build(&package, &tmp.path().join("before"), &names, 1);
    assert!(before["verdicts"]["functions"].as_array().unwrap().iter().all(|row| row["verdict"] == "refuted"));
    let answer = execute(Command::new(BOX).arg("requires").arg(&package).arg("--json"), 0);
    let answer: Value = serde_json::from_slice(&answer.stdout).unwrap();
    assert_eq!(answer["format"], "box-requires-1");
    let mut changed = source.to_owned();
    let rows = answer["rows"].as_array().unwrap();
    // The proof for all the paths of `Ids.set` is large. What the search finds, the kernels have to get.
    let (ids, rows): (Vec<_>, Vec<_>) =
        rows.iter().partition(|row| row["function"].as_str().unwrap().starts_with("words.Ids.") || row["function"] == "words.Rows.term");
    assert!(ids.len() == 3 && ids.iter().all(|row| row["found"] == "as it is"), "{ids:?}");
    for row in rows {
        assert_eq!(row["found"], "with these conditions", "{row}");
        let all = row["requires"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect::<Vec<_>>().join(" && ");
        let head = format!("pub fn {}(", row["function"].as_str().unwrap().trim_start_matches("words."));
        let at = changed.find(&head).unwrap();
        let brace = at + changed[at..].find("\n{").unwrap();
        // Its caller knows only the contract of a function with a loop.
        let gives = row["ensures"].as_array().unwrap().iter().map(|c| c.as_str().unwrap()).collect::<Vec<_>>().join(" && ");
        assert_eq!(gives, if row["function"] == "words.Rows.place" { "r < rows.ids.len()" } else { "" });
        let gives = if gives.is_empty() { gives } else { format!("\n    ensures {{ r => {gives} }}") };
        changed.insert_str(brace, &format!("\n    requires {all}{gives}"));
    }
    fs::write(&file, changed).unwrap();
    let names = [
        &names[..],
        &[
            "words.Rows.place",
            "words.Rows.find",
            "words.Ids.lookup",
            "words.Ids.set",
            "words.Rows.argument",
            "words.Rows.either",
            "words.Rows.both",
            "words.Rows.chosen",
        ],
    ]
    .concat();
    build(&package, &tmp.path().join("after"), &names, 0);
}

/// Each line of `names.txt` has several things that `a` could mean. A proof about the wrong one would be about another program.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn names_mean_what_they_mean_in_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let bodies = include_str!("names.txt").lines().collect::<Vec<_>>();
    let mut source = String::from("namespace words\npub enum Term { App(u32, u32), Var(u32), Nil }\n");
    let mut tests = String::from("namespace words\n");
    for (i, body) in bodies.iter().enumerate() {
        source.push_str(&format!("fn body{i}(t: Term, given: u32) -> bool {{ let a = given; {body} }}\n"));
        source.push_str(&format!("pub fn holds{i}() -> bool ensures {{ r => r }} {{ body{i}(Term.App(5, 0), 200) }}\n"));
        tests.push_str(&format!("test \"names{i}\" {{ assert holds{i}() }}\n"));
    }
    fs::write(package.join("words.blood"), &source).unwrap();
    let names = (0..bodies.len()).map(|i| format!("words.holds{i}")).collect::<Vec<_>>();
    // The clause is false for some, and an `ensures` that fails stops the VM too. So the tests ask without it.
    let report = build(&package, &tmp.path().join("names"), &names.iter().map(String::as_str).collect::<Vec<_>>(), 1);
    fs::write(package.join("words.blood"), source.replace(" ensures { r => r }", "")).unwrap();
    fs::write(package.join("test.blood"), tests).unwrap();
    let store = tempfile::tempdir().unwrap();
    let answer = execute(blood().current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "names"]), 1);
    let answer: Value = serde_json::from_slice(&answer.stdout).unwrap();
    let choices = answer["choices"].as_array().unwrap();
    let mut decided = 0;
    for (i, body) in bodies.iter().enumerate() {
        let ran = choices.iter().find(|c| c["name"].as_str().unwrap().ends_with(&format!(".names{i}"))).unwrap();
        let holds = match ran["observation"]["stop"].as_str().unwrap() {
            "Complete" => true,
            "Failed" => false,
            other => panic!("{body}: {other}"),
        };
        let row = report["verdicts"]["functions"].as_array().unwrap().iter().find(|r| r["function"] == names[i]).unwrap();
        match row["verdict"].as_str().unwrap() {
            "proved" => assert!(holds, "{body}"),
            "refuted" => assert!(!holds, "{body}"),
            // A loop, or an assignment inside a block.
            _ => continue,
        }
        decided += 1;
    }
    assert!(decided >= bodies.len() - 3, "only {decided} of {}", bodies.len());
}

/// A clause can call a function that looks at each element. The code relies on it, and callers have to keep it.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn a_clause_about_every_element_holds_in_both_kernels() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    let source = "namespace words
pub struct Row { next: u32, tag: u8 }
pub struct Rows { rows: Vec<Row>, hits: u32 }
pub fn linked(s: Rows) -> bool { for r in s.rows { if r.tag == 1 && r.next.to_u64() >= s.rows.len() { return false } }; true }
pub fn within(xs: [u32], n: u64) -> bool { for x in xs { if x.to_u64() >= n { return false } }; true }
pub fn pick(v: [u32], w: [u8], i: u64) -> u8 requires i < v.len() && within(v, w.len()) { w[v[i].to_u64()] }
pub fn last(mut s: Rows, i: u32) -> u32 requires linked(s) && i.to_u64() < s.rows.len() {
    let h = i
    while s.rows[h.to_u64()].tag == 1 { h = s.rows[h.to_u64()].next; s.hits = s.hits.wrapping_add(1) }
    h
}
pub fn put(mut v: Vec<u32>, w: [u8], i: u64) -> u8 requires i < v.len() && within(v, w.len()) && w.len() > 7 { v[i] = 7; pick(v, w, i) }
pub fn set(mut v: Vec<u32>, i: u64, n: u32) requires n < 10 && within(v, 10) && i < v.len() ensures { _ => within(v, 10) } { v[i] = n }
pub enum Node { App(u32, u32), Leaf(u32) }
pub struct Own { base: u32, nodes: Vec<Node>, rows: Vec<Node> }
pub fn there(k: Own, t: u32) -> bool { if t < k.base { t.to_u64() < k.rows.len() } else { t.wrapping_sub(k.base).to_u64() < k.nodes.len() } }
pub fn rows(k: Own) -> bool { for n in k.rows { if n is .App(f, _) && !there(k, f) { return false } }; true }
pub fn nodes(k: Own) -> bool { for n in k.nodes { if n is .App(f, _) && !there(k, f) { return false } }; true }
pub fn at(k: Own, t: u32) -> Node { if t < k.base { k.rows[t.to_u64()] } else { k.nodes[(t - k.base).to_u64()] } }
pub fn some(xs: Vec<u32>) -> bool { for x in xs { if x == 0 { return false } }; true }
pub fn long(v: Vec<u32>) -> u32 requires some(v) && v.len() > 70 && v[0] != v[1] { v[70] }
pub fn head(k: Own, t: u32) -> u32 requires rows(k) && nodes(k) && there(k, t) { let h = t; while at(k, h) is .App(f, _) { h = f }; h }
pub fn keep(mut v: Vec<u32>, w: [u8], i: u64) -> u8 requires w.len() == 10 && within(v, 10) && i < v.len() { set(mut v, i, 4); if i < v.len() { w[v[i].to_u64()] } else { 0 } }
";
    let names = ["words.pick", "words.last", "words.put", "words.set", "words.keep", "words.head"];
    fs::write(package.join("words.blood"), source).unwrap();
    let report = build(&package, &tmp.path().join("good"), &names, 0);
    for row in report["verdicts"]["functions"].as_array().unwrap() {
        assert_eq!(row["verdict"], "proved");
        assert!(row["given"].to_string().contains("clause about every element"), "{row}");
    }
    // Box can't tell whether any input is admitted here, so its proofs may say nothing.
    let report = build(&package, &tmp.path().join("unsure"), &["words.long"], 2);
    let row = &report["verdicts"]["functions"][0];
    assert_eq!(row["verdict"], "unknown");
    assert!(row["why"].to_string().contains("found no input that meets it"), "{row}");
    // The VM looks at each element too, and stops at the call that breaks the clause.
    fs::write(
        package.join("test.blood"),
        "namespace words
test \"every element fits\" { assert pick([1, 0], [3, 4], 0) == 4 }
test \"every element but one\" { assert pick([1, 7], [3, 4], 0) == 4 }
",
    )
    .unwrap();
    let store = tempfile::tempdir().unwrap();
    let answer = execute(blood().current_dir(&package).arg("--db").arg(store.path()).args(["--json", "test", "--engine", "vm", "-k", "every"]), 1);
    let answer: Value = serde_json::from_slice(&answer.stdout).unwrap();
    let stops = answer["choices"].as_array().unwrap().iter().map(|c| (c["name"].to_string().contains("but one"), c["observation"]["stop"] == "Complete"));
    assert!(stops.clone().count() == 2 && stops.clone().all(|(broken, passed)| broken != passed), "{answer}");
    fs::remove_file(package.join("test.blood")).unwrap();
    // An element that may not fit.
    fs::write(package.join("words.blood"), source.replace(" && w.len() > 7", "").replace("requires n < 10 && within", "requires n < 11 && within")).unwrap();
    let report = build(&package, &tmp.path().join("bad"), &names, 1);
    let verdicts = report["verdicts"]["functions"].as_array().unwrap().iter().map(|r| r["verdict"].as_str().unwrap()).collect::<Vec<_>>();
    // In the order of the names: head, keep, last, pick, put, set. `set` is safe, but breaks its promise.
    assert_eq!(verdicts, ["proved", "open", "proved", "proved", "open", "partial"]);
}

/// What [WHY-BOX.md](../../WHY-BOX.md) shows with the search example. If this fails, the document is wrong.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn the_search_example_is_what_the_document_says() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("search");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "search.blood"] {
        fs::copy(Path::new("examples/search").join(name), package.join(name)).unwrap();
    }
    let names = ["mid", "find", "row", "first"];
    // The proof of the loop has 11 MB of text, and the kernels need more than the usual two minutes when the computer is busy.
    let good = build_within(&package, &tmp.path().join("good"), &names, 0, Some(600));
    let rows = good["verdicts"]["functions"].as_array().unwrap();
    assert!(rows.len() == names.len() && rows.iter().all(|row| row["verdict"] == "proved"), "{rows:?}");
    // The loop: Box says which invariant it found, and what it takes for granted about a slice.
    let find = rows.iter().find(|row| row["function"] == "search.find").unwrap();
    let given = find["given"].to_string();
    assert!(given.contains("lo <= hi") && given.contains("fewer than 2^48 elements"), "{given}");
    let propose = |names: &[&str]| {
        let mut cmd = Command::new(BOX);
        cmd.arg("requires").arg(&package).arg("--json");
        for name in names {
            cmd.arg("--only").arg(name);
        }
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, 0).stdout).unwrap();
        let rows = answer["rows"].as_array().unwrap().iter();
        rows.map(|row| (row["function"].as_str().unwrap().to_owned(), row["requires"].clone())).collect::<std::collections::BTreeMap<_, _>>()
    };
    // The first try at the middle passes its test. The input that Box finds traps in the VM too.
    let file = package.join("search.blood");
    let source = fs::read_to_string(&file).unwrap();
    assert_eq!(source.matches("    lo + (hi - lo) / 2\n").count(), 1);
    fs::write(&file, source.replace("    lo + (hi - lo) / 2\n", "    (lo + hi) / 2\n")).unwrap();
    let bad = build(&package, &tmp.path().join("bad"), &["mid"], 1);
    assert_eq!(bad["verdicts"]["functions"][0]["verdict"], "refuted");
    let at = &bad["definitions"]["search.mid"]["claims"][0]["counterexample"];
    let word = |name: &str| at[name].as_str().unwrap().parse::<u32>().unwrap();
    let (lo, hi) = (word("lo"), word("hi"));
    assert!(lo <= hi && lo.checked_add(hi).is_none(), "{at}");
    let vm = |package: &Path, name: &str, exit: i32| {
        let mut cmd = blood();
        cmd.current_dir(package).arg("--db").arg(tmp.path().join(name)).args(["--json", "test", "--engine", "vm", "-k", name]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        answer["choices"][0]["observation"].clone()
    };
    assert_eq!(vm(&package, "small cases", 0)["stop"], "Complete");
    fs::write(package.join("test.blood"), format!("namespace search\ntest \"what Box found\" {{ assert mid({lo}, {hi}) == 0 }}\n")).unwrap();
    assert_eq!(vm(&package, "what Box found", 1)["detail"], "integer_overflow");
    fs::remove_file(package.join("test.blood")).unwrap();
    // Or keep the code and say what it needs.
    assert_eq!(propose(&["mid"])["search.mid"], serde_json::json!(["lo <= 4294967295 - hi"]));
    // Without their clauses the two readers of the table are refuted, and Box proposes the clauses again.
    let clauses = ["\n    requires i < rows.len()", "\n    requires rows.len() > 0"];
    assert!(clauses.iter().all(|clause| source.matches(clause).count() == 1));
    fs::write(&file, clauses.iter().fold(source, |text, clause| text.replace(clause, ""))).unwrap();
    let bare = build(&package, &tmp.path().join("bare"), &["row", "first"], 1);
    assert!(bare["verdicts"]["functions"].as_array().unwrap().iter().all(|row| row["verdict"] == "refuted"));
    let found = propose(&["row", "first"]);
    assert_eq!(found["search.row"], serde_json::json!(["i < rows.len()"]));
    assert_eq!(found["search.first"], serde_json::json!(["0 < rows.len()"]));
}

/// The lesson of the ring: with one character more, a ring of one place breaks the clause, in the VM too.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn a_ring_of_one_place_stops_in_the_vm_too() {
    let tmp = tempfile::tempdir().unwrap();
    let package = tmp.path().join("ring");
    fs::create_dir(&package).unwrap();
    for name in ["package.blood", "ring.blood"] {
        fs::copy(Path::new("examples/ring").join(name), package.join(name)).unwrap();
    }
    let good = build(&package, &tmp.path().join("good"), &["next"], 0);
    assert_eq!(good["verdicts"]["functions"][0]["verdict"], "proved");
    let file = package.join("ring.blood");
    let source = fs::read_to_string(&file).unwrap();
    assert_eq!(source.matches("i + 1 < size").count(), 1);
    fs::write(&file, source.replace("i + 1 < size", "i + 1 <= size")).unwrap();
    let bad = build(&package, &tmp.path().join("bad"), &["next"], 1);
    let claims = bad["definitions"]["ring.next"]["claims"].as_array().unwrap();
    // Nothing traps, and the result is no place of the ring.
    assert_eq!(claims.iter().map(|claim| claim["verdict"].as_str().unwrap()).collect::<Vec<_>>(), ["proved", "refuted"]);
    let at = &claims[1]["counterexample"];
    assert_eq!((at["i"].as_str(), at["size"].as_str()), (Some("0"), Some("1")));
    fs::write(package.join("test.blood"), "namespace ring\ntest \"one place\" { assert next(0, 1) == 0 }\n").unwrap();
    let mut cmd = blood();
    cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", "one place"]);
    let answer: Value = serde_json::from_slice(&execute(&mut cmd, 1).stdout).unwrap();
    assert_eq!(answer["choices"][0]["observation"]["detail"], "ensures_violation");
}

/// Blood takes several clauses of a kind on one function, in any order, and stops at the first that is false. Box reads
/// them the same way, and says which clause an input breaks.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn several_clauses_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("clauses.blood"),
        "namespace words
        pub fn both(a: u32, b: u32) -> u32 requires a <= 100 requires b <= 100 ensures { r => r >= a } ensures { s => s >= b } { if a < b { b } else { a } }
        pub fn mixed(a: u32, b: u32) -> u32 ensures { r => r >= a } requires a <= 100 ensures { s => s >= b } requires b <= 100 { a + b }
        pub fn late(a: u32, b: u32) -> u32 ensures { r => r <= a } ensures { s => s >= b } { if a < b { a } else { b } }
        pub fn early(a: u32, b: u32) -> u32 ensures { r => r >= b } ensures { s => s <= a } { if a < b { a } else { b } }
        pub fn calls(a: u32, b: u32) -> u32 requires a <= 100 { both(a, b) }
        pub fn never(a: u32) -> u32 requires a < 9 requires a > 9 ensures { r => r == 0 } { a }
    ",
    )
    .unwrap();
    // Nothing is known about `never`, so the answer of the whole run is 2.
    let report = build(&package, &tmp.path().join("clauses"), &["both", "mixed", "late", "early", "calls", "never"], 2);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|row| row["function"] == format!("words.{name}")).unwrap_or_else(|| panic!("no row for {name}"));
    let asked = |name: &str| row(name)["asked"].as_array().unwrap().iter().map(|q| q["verdict"].as_str().unwrap().to_owned()).collect::<Vec<_>>();
    for name in ["both", "mixed"] {
        assert_eq!((row(name)["verdict"].as_str(), asked(name)), (Some("proved"), vec!["proved".to_owned(); 2]), "{name}");
    }
    // The report keeps the words of every clause, each kind in the order of the text. Each `requires` has a line of its own.
    let given = row("mixed")["given"].as_array().unwrap().iter().map(|line| line.as_str().unwrap()).collect::<Vec<_>>();
    assert_eq!(given, ["pub fn mixed(a: u32, b: u32) -> u32", "requires a <= 100", "requires b <= 100"]);
    assert_eq!(row("mixed")["asked"][1]["text"], "returns and satisfies ensures { r => r >= a } ensures { s => s >= b }");
    // A condition that no input meets is no proof, although nothing can go wrong then.
    assert_eq!((row("never")["verdict"].as_str(), row("never")["why"][0]["message"].as_str()), (Some("unknown"), Some("the precondition admits no input")));
    // One wrong clause refutes the function, whether it stands last or first. Nothing traps, and Box names the clause.
    let mut tests = String::from("namespace words\n");
    for (name, clause) in [("late", "ensures { s => s >= b }"), ("early", "ensures { r => r >= b }")] {
        assert_eq!((row(name)["verdict"].as_str(), asked(name)), (Some("refuted"), vec!["proved".to_owned(), "refuted".to_owned()]), "{name}");
        let message = row(name)["why"][0]["message"].as_str().unwrap();
        assert!(message.ends_with(&format!(" in the Blood model. The clause that is false there is {clause}")), "{message}");
        let at = &report["definitions"][format!("words.{name}")]["claims"][1]["counterexample"];
        let (a, b) = (at["a"].as_str().unwrap(), at["b"].as_str().unwrap());
        tests += &format!("test \"{name} clause\" {{ assert {name}({a}, {b}) == {a} }}\n");
    }
    // A caller has to meet every `requires` of the function that it calls. Here nothing says that `b` is small.
    assert_eq!((row("calls")["verdict"].as_str(), asked("calls")), (Some("refuted"), vec!["refuted".to_owned()]));
    let at = &report["definitions"]["words.calls"]["claims"][0]["counterexample"];
    let (a, b) = (at["a"].as_str().unwrap().parse::<u32>().unwrap(), at["b"].as_str().unwrap().parse::<u32>().unwrap());
    assert!(a <= 100 && b > 100, "calls({a}, {b})");
    tests += &format!("test \"second condition\" {{ assert calls({a}, {b}) == {b} }}\n");
    // Blood stops each of the three at the same place.
    fs::write(package.join("test.blood"), tests).unwrap();
    for (test, stop) in [("late clause", "ensures_violation"), ("early clause", "ensures_violation"), ("second condition", "requires_violation")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, 1).stdout).unwrap();
        assert_eq!(answer["choices"][0]["observation"]["detail"], stop, "{test}: {answer}");
    }
}

/// `@export` gives a function a name for code in C. Blood runs the same body with the same checks of its clauses, and Box
/// asks the same of it.
#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn exported_functions_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    // A package that exports functions has to name their symbols.
    let manifest = fs::read_to_string(package.join("package.blood")).unwrap();
    assert!(manifest.contains("    caps: []\n"));
    fs::write(package.join("package.blood"), manifest.replace("    caps: []\n", "    caps: []\n    ffi: Ffi { symbols: [\"words_*\"] }\n")).unwrap();
    fs::write(
        package.join("exports.blood"),
        "namespace words
        pub fn plain(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 ensures { r => r >= a } { a + b }
        @export(\"words_sum\")
        pub fn sum(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 ensures { r => r >= a } { a + b }
        @export(\"words_over\")
        pub fn over(a: u32, b: u32) -> u32 requires a <= 100 && b <= 100 ensures { r => r > a } { a + b }
        @export(\"words_loose\")
        pub fn loose(a: u32, b: u32) -> u32 requires a <= 100 { sum(a, b) }
        @export(\"words_first\")
        pub fn first(s: [u8]) -> u8 { if s.len() > 0 { s[0] } else { 0 } }
        @export(\"words_step\")
        pub fn step(mut n: u32) -> bool ensures { r => n <= 10 || !r } { if n < 10 { n += 1\n true } else { false } }
        @export(\"words_peek\")
        pub fn peek(p: std.ffi.Ptr<u8>, a: u32) -> u32 { a }
    ",
    )
    .unwrap();
    // Box doesn't read `peek`, so the answer of the whole run is 2.
    let report = build(&package, &tmp.path().join("exports"), &["plain", "sum", "over", "loose", "first", "step", "peek"], 2);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    let row = |name: &str| rows.iter().find(|row| row["function"] == format!("words.{name}")).unwrap_or_else(|| panic!("no row for {name}"));
    let asked = |name: &str| {
        row(name)["asked"]
            .as_array()
            .unwrap()
            .iter()
            .map(|q| (q["text"].as_str().unwrap().to_owned(), q["verdict"].as_str().unwrap().to_owned()))
            .collect::<Vec<_>>()
    };
    let verdicts = |name: &str| asked(name).into_iter().map(|(_, verdict)| verdict).collect::<Vec<_>>();
    let given = |name: &str| row(name)["given"].as_array().unwrap().iter().map(|line| line.as_str().unwrap().to_owned()).collect::<Vec<_>>();
    // The exported function is asked what the plain one is asked, and both kernels answer the same.
    assert_eq!((row("plain")["verdict"].as_str(), verdicts("plain")), (Some("proved"), vec!["proved".to_owned(); 2]));
    assert_eq!((row("sum")["verdict"].as_str(), asked("sum")), (Some("proved"), asked("plain")));
    // The report says who the proof is for: Blood's compiler checks a call in Blood, and nothing checks one from C.
    assert_eq!(given("plain"), ["pub fn plain(a: u32, b: u32) -> u32", "requires a <= 100 && b <= 100"]);
    let c = "a caller in C, which Blood's compiler can't check, passes values of these types";
    assert_eq!(
        given("sum"),
        [
            "pub fn sum(a: u32, b: u32) -> u32".to_owned(),
            "requires a <= 100 && b <= 100".to_owned(),
            format!("@export(\"words_sum\"): {c} that meet every requires")
        ]
    );
    assert_eq!(given("first")[..2], ["pub fn first(s: [ u8 ]) -> u8".to_owned(), format!("@export(\"words_first\"): {c}")]);
    for name in ["first", "step"] {
        assert_eq!(row(name)["verdict"], "proved", "{name}");
    }
    // A pointer is checked at the border, and the body doesn't say so. Box gives no answer about such a function.
    assert_eq!((row("peek")["verdict"].as_str(), row("peek")["asked"].as_array().map(Vec::len)), (Some("unknown"), Some(0)));
    let why = row("peek")["why"][0]["message"].as_str().unwrap();
    assert!(why.contains("unsupported type of p in an exported function"), "{why}");
    // A clause that says too much is refuted as in a plain function.
    assert_eq!((row("over")["verdict"].as_str(), verdicts("over")), (Some("refuted"), vec!["proved".to_owned(), "refuted".to_owned()]));
    let at = &report["definitions"]["words.over"]["claims"][1]["counterexample"];
    let (a, b) = (at["a"].as_str().unwrap().parse::<u32>().unwrap(), at["b"].as_str().unwrap().parse::<u32>().unwrap());
    assert!(a <= 100 && b == 0, "over({a}, {b})");
    let mut tests = format!("namespace words\ntest \"clause of an export\" {{ assert over({a}, {b}) == {a} }}\n");
    // An exported function that calls another has to keep its `requires`, as every caller in Blood.
    assert_eq!((row("loose")["verdict"].as_str(), verdicts("loose")), (Some("refuted"), vec!["refuted".to_owned()]));
    let at = &report["definitions"]["words.loose"]["claims"][0]["counterexample"];
    let (a, b) = (at["a"].as_str().unwrap().parse::<u32>().unwrap(), at["b"].as_str().unwrap().parse::<u32>().unwrap());
    assert!(a <= 100 && b > 100, "loose({a}, {b})");
    tests += &format!("test \"condition of an export\" {{ assert loose({a}, {b}) == {b} }}\n");
    tests += "test \"both sums\" { assert sum(3, 5) == plain(3, 5) }\n";
    // Blood stops each at the same place, and runs the exported function as the plain one.
    fs::write(package.join("test.blood"), tests).unwrap();
    for (test, exit, stop) in [("clause of an export", 1, "ensures_violation"), ("condition of an export", 1, "requires_violation"), ("both sums", 0, "")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        assert_eq!(answer["choices"][0]["observation"]["detail"], stop, "{test}: {answer}");
        assert_eq!(answer["choices"][0]["observation"]["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{test}: {answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn saturating_words_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("limits.blood"),
        "namespace limits
        pub fn gain(a: u8, b: u8) -> u8 ensures { r => r >= a && r >= b } { a.saturating_add(b) }
        pub fn left(a: u32, b: u32) -> u32 ensures { r => a > b && r == a - b || a <= b && r == 0 } { std.u32.saturating_sub(a, b) }
        pub fn grows(a: u8) -> u8 ensures { r => r > a } { std.u8.saturating_add(a, 1) }
    ",
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("limits"), &["limits.gain", "limits.left", "limits.grows"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for (name, result) in [("limits.gain", "proved"), ("limits.left", "proved"), ("limits.grows", "refuted")] {
        let row = rows.iter().find(|row| row["function"] == name).unwrap();
        assert_eq!(row["asked"][0]["verdict"], "proved", "{row}");
        assert_eq!(row["asked"][1]["verdict"], result, "{row}");
    }
    assert_eq!(report["definitions"]["limits.grows"]["claims"][1]["counterexample"]["a"], "255");
    fs::write(
        package.join("test.blood"),
        r#"namespace limits
        test "clamped results" {
            assert gain(254, 2) == 255
            assert gain(7, 3) == 10
            assert left(2, 3) == 0
            assert left(3, 3) == 0
            assert left(9, 4) == 5
        }
        test "strict growth" { assert grows(255) == 255 }
        "#,
    )
    .unwrap();
    for (test, exit, detail) in [("clamped results", 0, ""), ("strict growth", 1, "ensures_violation")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn byte_literals_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("tags.blood"),
        r#"namespace tags
        pub fn byte(i: u64) -> u8 requires i < 2 ensures { r => r == 104 || r == 105 } { b"hi"[i] }
        pub fn wrong(i: u64) -> u8 requires i < 2 ensures { r => r == 104 } { b"hi"[i] }
        pub fn tag(a: [u8]) -> bool { a == b"hi" }
        "#,
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("tags"), &["tags.byte", "tags.wrong", "tags.tag"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for (name, result) in [("tags.byte", "proved"), ("tags.wrong", "refuted"), ("tags.tag", "proved")] {
        let row = rows.iter().find(|row| row["function"] == name).unwrap();
        assert_eq!(row["verdict"], result, "{row}");
    }
    assert_eq!(report["definitions"]["tags.wrong"]["claims"][1]["counterexample"]["i"], "1");
    fs::write(
        package.join("test.blood"),
        r#"namespace tags
        test "read bytes" {
            assert tag(b"hi")
            assert !tag(b"ho")
            assert byte(0) == 104
            assert byte(1) == 105
        }
        test "second byte" { assert wrong(1) == 105 }
        "#,
    )
    .unwrap();
    for (test, exit, detail) in [("read bytes", 0, ""), ("second byte", 1, "ensures_violation")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn while_counts_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("count.blood"),
        r#"
namespace count
pub fn tally(a: [u8]) -> u64 ensures { r => r <= a.len() } {
    let i: u64 = 0
    let hits: u64 = 0
    while i < a.len() {
        if a[i] == 1 { hits += 1 }
        i += 1
    }
    hits
}
test "counts" { assert tally([1, 2, 1]) == 2 }
pub fn mark(a: [u8], mut out: [u8]) -> u64 requires a.len() == out.len() ensures { r => r <= a.len() } {
    let i: u64 = 0
    let hits: u64 = 0
    while i < a.len() {
        if a[i] == 1 {
            out[i] = 7
            hits += 1
        }
        i += 1
    }
    hits
}
pub fn twice(a: [u8]) -> u64 ensures { r => r <= a.len() } {
    let i: u64 = 0
    let hits: u64 = 0
    while i < a.len() {
        if a[i] == 1 { hits += 2 }
        i += 1
    }
    hits
}
test "writes" {
    let flags: [u8; 2] = [0, 0]
    assert mark([1, 0], mut flags) == 1
    assert flags[0] == 7
}
test "overcount" { assert twice([1]) == 2 }
"#,
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("counts"), &["count.tally", "count.mark", "count.twice"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for name in ["count.tally", "count.mark", "count.twice"] {
        let row = rows.iter().find(|row| row["function"] == name).unwrap();
        if name == "count.twice" {
            assert_eq!(row["verdict"], "open", "{row}");
        } else {
            assert_eq!(row["verdict"], "proved", "{row}");
            assert!(row["given"].as_array().unwrap().iter().any(|line| line.as_str().unwrap().contains("hits <= i")), "{row}");
        }
    }
    for (test, exit, detail) in [("counts", 0, ""), ("writes", 0, ""), ("overcount", 1, "ensures_violation")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn variable_divisors_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("buckets.blood"),
        r#"namespace buckets
        pub fn offset(x: u32, n: u32) -> i32 requires n > 0 ensures { r => r >= 0 && r.to_u32() < n } {
            ((x & 2147483647) % n).to_i32()
        }
        pub fn pages(x: u32, n: u32) -> u32 requires x < n ensures { r => r == 0 } { x / n }
        pub fn strict(x: u32, n: u32) -> u32 requires n > 0 ensures { r => r < x } { x % n }
        test "bounds" {
            assert offset(4294967295, 4294967295) == 2147483647
            assert offset(17, 5) == 2
            assert pages(4, 5) == 0
        }
        test "same remainder" { assert strict(4, 5) == 4 }
        "#,
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("divisors"), &["buckets.offset", "buckets.pages", "buckets.strict"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for (name, result) in [("buckets.offset", "proved"), ("buckets.pages", "proved"), ("buckets.strict", "open")] {
        let row = rows.iter().find(|row| row["function"] == name).unwrap();
        assert_eq!(row["asked"][0]["verdict"], "proved", "{row}");
        assert_eq!(row["asked"][1]["verdict"], result, "{row}");
    }
    for (test, exit, detail) in [("bounds", 0, ""), ("same remainder", 1, "ensures_violation")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn shrinking_intervals_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("interval.blood"),
        r#"namespace interval

pub fn find(xs: [u32], key: u32) -> u64
    ensures { at => at <= xs.len() }
{
    let (lo, hi) = (0u64, xs.len())
    while lo < hi {
        let m = lo + (hi - lo) / 2
        if xs[m] < key { lo = m + 1 } else { hi = m }
    }
    lo
}

pub fn edge(xs: [u32], key: u32) -> u64
    ensures { at => at <= xs.len() }
{
    let (lo, hi) = (0u64, xs.len())
    while hi - lo > 1 {
        let m = lo + (hi - lo) / 2
        if xs[m] < key { lo = m } else { hi = m }
    }
    lo
}

pub fn over(xs: [u32], key: u32) -> u64 {
    let (lo, hi) = (0u64, xs.len())
    while hi - lo > 1 {
        let m = lo + (hi - lo) / 2
        if xs[m] < key { lo = m + 2 } else { hi = m }
    }
    lo
}

pub fn late(xs: [u32]) -> u32 {
    let (lo, hi) = (0u64, xs.len())
    while lo < hi {
        let m = lo + (hi - lo) / 2
        if xs[m + 1] == 0 { hi = m } else { lo = m + 1 }
    }
    0
}

test "bounded" {
    assert find([1, 3, 5, 7], 5) == 2
    assert find([1, 3, 5, 7], 9) == 4
    assert edge([1, 3, 5, 7], 5) == 1
    assert edge([1], 9) == 0
}
test "underflow" { assert over([1, 2], 3) == 3 }
test "past end" { assert late([2]) == 0 }
"#,
    )
    .unwrap();
    let names = ["interval.find", "interval.edge", "interval.over", "interval.late"];
    let report = build_within(&package, &tmp.path().join("out"), &names, 1, Some(180));
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    assert_eq!(rows.len(), names.len());
    for name in names {
        let row = rows.iter().find(|r| r["function"] == name).unwrap();
        if matches!(name, "interval.find" | "interval.edge") {
            assert_eq!(row["verdict"], "proved", "{row}");
            assert_eq!(row["asked"].as_array().unwrap().len(), 2);
            assert!(row["given"].as_array().unwrap().iter().any(|s| s.as_str().unwrap().contains("lo <= hi")));
        } else {
            assert_eq!(row["verdict"], "open", "{row}");
            assert!(!row["why"].as_array().unwrap().is_empty());
        }
    }
    for (test, exit, detail) in [("bounded", 0, ""), ("underflow", 1, "integer_overflow"), ("past end", 1, "bounds_check")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn guarded_labels_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("stride.blood"),
        r#"
namespace stride
pub fn label(first: u64, stop: u64, mut tags: [u64]) -> bool {
    if first > stop { return false }
    let width = stop - first
    if tags.len() != width { return false }
    let pos: u64 = 0
    while pos < width {
        tags[pos] = first + pos
        pos += 1
    }
    true
}
pub fn extra(first: u64, stop: u64, mut tags: [u64]) -> bool {
    if first > stop { return false }
    let width = stop - first
    if tags.len() != width { return false }
    let pos: u64 = 0
    while pos < width {
        tags[pos] = first + pos + 2
        pos += 1
    }
    true
}
test "labels" {
    let tags: [u64; 2] = [0, 0]
    assert label(8, 10, mut tags)
    assert tags[1] == 9
}
test "extra step" {
    let tags: [u64; 1] = [0]
    assert extra(18446744073709551614, 18446744073709551615, mut tags)
}
"#,
    )
    .unwrap();
    let report = build(&package, &tmp.path().join("labels"), &["stride.label", "stride.extra"], 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    let row = |name| rows.iter().find(|row| row["function"] == name).unwrap();
    assert_eq!(row("stride.label")["verdict"], "proved", "{rows:?}");
    assert_eq!(row("stride.extra")["verdict"], "open", "{rows:?}");
    for (test, exit, detail) in [("labels", 0, ""), ("extra step", 1, "integer_overflow")] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], detail, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn wide_division_agrees_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("scale.blood"),
        r#"namespace scale
pub fn share(capacity: u64, used: u64, size: u64) -> u64
    requires size > 0 && used <= size
    ensures { r => r <= capacity }
{
    let full = capacity.mul_wide(used)
    let (q, _) = std.u64.div_rem_wide(full, size) ?? (18446744073709551615, 0)
    q
}
pub fn left(x: u64, y: u64, n: u64) -> u64 requires n > 0 ensures { r => r < n } {
    let (_, rest) = std.u64.div_rem_wide(std.u64.mul_wide(x, y), n) ?? (0, 0)
    rest
}
pub fn cancel(x: u64, n: u64) -> u64 requires n > 0 ensures { r => r == x } {
    let (q, _) = std.u64.div_rem_wide(x.mul_wide(n), n) ?? (0, 0)
    q
}
pub fn strict(x: u64, y: u64, n: u64) -> u64 requires n > 0 && y <= n ensures { r => r < x } {
    let (q, _) = std.u64.div_rem_wide(x.mul_wide(y), n) ?? (0, 0)
    q
}
pub fn missing(x: u64, n: u64) -> u64 ensures { r => r == x } {
    let (q, _) = std.u64.div_rem_wide(x.mul_wide(n), n) ?? (0, 0)
    q
}
pub fn fallback(x: u64, y: u64, n: u64) -> u64 {
    let (q, _) = std.u64.div_rem_wide(x.mul_wide(y), n) ?? (17, 0)
    q
}
test "split" {
    assert share(18446744073709551615, 2, 3) == 12297829382473034410
    assert share(0, 0, 1) == 0
    assert cancel(18446744073709551615, 18446744073709551615) == 18446744073709551615
    assert left(9223372036854775808, 2, 3) == 1
    assert fallback(7, 3, 0) == 17
    assert fallback(9223372036854775808, 2, 1) == 17
    assert fallback(9223372036854775808, 2, 2) == 9223372036854775808
}
test "equal factors" { assert strict(6, 9, 9) == 6 }
test "zero denominator" { assert missing(7, 0) == 7 }
"#,
    )
    .unwrap();
    let names = ["scale.share", "scale.left", "scale.cancel", "scale.strict", "scale.missing"];
    let report = build(&package, &tmp.path().join("wide"), &names, 1);
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for name in names {
        let row = rows.iter().find(|row| row["function"] == name).unwrap();
        let wrong = matches!(name, "scale.strict" | "scale.missing");
        assert_eq!(row["asked"][0]["verdict"], "proved", "{row}");
        assert_eq!(row["asked"][1]["verdict"], if wrong { "open" } else { "proved" }, "{row}");
        assert!(row["given"].as_array().unwrap().iter().any(|s| s.as_str().unwrap().contains("div_rem_wide")), "{row}");
    }
    for (test, exit) in [("split", 0), ("equal factors", 1), ("zero denominator", 1)] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], if exit == 0 { "" } else { "ensures_violation" }, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn signed_products_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let package = copy(tmp.path());
    fs::write(
        package.join("ledger.blood"),
        r#"namespace ledger
        pub fn doubled(x: i64) -> i64
            requires x >= -4611686018427387904 && x < 4611686018427387904
            ensures { r => r == x + x }
        { x * 2 }
        pub fn negate(x: i64) -> i64 requires x != std.i64.MIN ensures { r => r == -x } { -1 * x }
        pub fn bad_negate(x: i64) -> i64 { x * -1 }
        pub fn outside(x: i64) -> i64 requires x >= -4611686018427387904 { x * 2 }
        pub fn amount(x: i64, y: i64) -> i64
            requires x >= -1024 && x <= 1024 && y >= -1024 && y <= 1024
        { x * y }
        pub fn unchecked(x: i64, y: i64) -> i64 { x * y }
        "#,
    )
    .unwrap();
    let names = ["ledger.doubled", "ledger.negate", "ledger.amount", "ledger.bad_negate", "ledger.outside", "ledger.unchecked"];
    let report = build_within(&package, &tmp.path().join("products"), &names, 1, Some(120));
    let rows = report["verdicts"]["functions"].as_array().unwrap();
    for (i, name) in names.iter().enumerate() {
        let row = rows.iter().find(|row| row["function"] == *name).unwrap();
        assert_eq!(row["verdict"], if i < 3 { "proved" } else { "refuted" }, "{row}");
    }
    let counter = |name: &str, var: &str| report["definitions"][name]["claims"][0]["counterexample"][var].as_str().unwrap().parse::<i64>().unwrap();
    assert_eq!(counter("ledger.bad_negate", "x"), i64::MIN);
    assert_eq!(counter("ledger.outside", "x"), 1 << 62);
    let (x, y) = (counter("ledger.unchecked", "x"), counter("ledger.unchecked", "y"));
    assert!(x.checked_mul(y).is_none(), "{x} * {y}");
    fs::write(
        package.join("test.blood"),
        format!(
            r#"namespace ledger
        test "limits" {{
            assert doubled(-4611686018427387904) == std.i64.MIN
            assert doubled(4611686018427387903) == 9223372036854775806
            assert negate(9223372036854775807) == -9223372036854775807
            assert amount(-1024, -1024) == 1048576
            assert unchecked(std.i64.MIN, 1) == std.i64.MIN
            assert unchecked(-4611686018427387904, 2) == std.i64.MIN
        }}
        test "one too big" {{ assert outside(4611686018427387904) == 0 }}
        test "minimum" {{ assert bad_negate(std.i64.MIN) == 0 }}
        test "dynamic" {{ assert unchecked({x}, {y}) == 0 }}
        "#
        ),
    )
    .unwrap();
    for (test, exit) in [("limits", 0), ("one too big", 1), ("minimum", 1), ("dynamic", 1)] {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(tmp.path().join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, exit).stdout).unwrap();
        let observation = &answer["choices"][0]["observation"];
        assert_eq!(observation["detail"], if exit == 0 { "" } else { "integer_overflow" }, "{answer}");
        assert_eq!(observation["stop"], if exit == 0 { "Complete" } else { "Failed" }, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn independent_service_replies_agree_with_the_vm() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let package = copy(root);
    fs::write(
        package.join("reading.blood"),
        r#"namespace reading
        pub service Meter {
            fn read() -> u8;
            fn at(i: u8) -> u8;
        }
        pub layer Meter.Full: Meter {
            fn read() -> u8 { 255 }
            fn at(i: u8) -> u8 { i }
        }
        pub layer Meter.Zero: Meter {
            fn read() -> u8 { 0 }
            fn at(i: u8) -> u8 { 0 }
        }
        pub fn limit(max: u8) -> u8 needs { Meter } ensures { n => n <= max } {
            let n = Meter.read()
            if n > max { max } else { n }
        }
        pub fn strict(max: u8) -> u8 needs { Meter } ensures { n => n < max } { limit(max) }
        pub fn plus() -> u8 needs { Meter } { Meter.read() + 1 }
        pub fn count(i: u8) -> u8 needs { Meter } requires i < 255 { Meter.at(i + 1) }
        pub fn over(i: u8) -> u8 needs { Meter } { Meter.at(i + 1) }
        pub fn gated(i: u8) -> bool needs { Meter } { i < 255 && Meter.at(i + 1) != 0 }
        pub fn repeat() -> bool needs { Meter } ensures { r => r } { Meter.read() == Meter.read() }
        pub enum Failure { Empty }
        pub service Fallible { fn read() -> u8 fails { Failure }; }
        pub fn fallback() -> u8 needs { Fallible } { Fallible.read() ?? 3 }
        test "two providers" {
            provide { Meter.Full } { assert limit(7) == 7 }
            provide { Meter.Zero } { assert limit(7) == 0 }
        }
        test "arguments" { provide { Meter.Full } { assert count(254) == 255; assert !gated(255) } }
        test "strict bound" { provide { Meter.Full } { assert strict(7) == 7 } }
        test "added" { provide { Meter.Full } { assert plus() == 0 } }
        test "overflow" { provide { Meter.Zero } { assert over(255) == 0 } }
        "#,
    )
    .unwrap();
    let mut cmd = Command::new(BOX);
    let evidence = root.join("evidence");
    let record = root.join("record");
    cmd.arg("build").arg(&package).arg("--out").arg(&evidence).arg("--record").arg(&record).arg("--json");
    let names = ["limit", "count", "gated", "strict", "plus", "over", "repeat", "fallback"];
    for name in names {
        cmd.arg("--only").arg(format!("reading.{name}"));
    }
    let output = execute(&mut cmd, 2);
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report, read(evidence.join("report.json")));
    let lineage = read(record.join("lineage.json"));
    assert!(lineage["basis"]["direct_callers_sha256"]["reading.Meter"].is_string());
    let rows = lineage["functions"].as_array().unwrap();
    assert_eq!(rows.len(), names.len());
    let row = |name: &str| rows.iter().find(|r| r["function"] == format!("reading.{name}")).unwrap();
    for name in ["limit", "count", "gated"] {
        let r = row(name);
        assert_eq!(r["verdict"], "proved", "{r}");
        assert_eq!(r["model"]["service_requirements"], serde_json::json!(["reading.Meter"]));
        let method = if name == "limit" { "reading.Meter.read" } else { "reading.Meter.at" };
        let reply = &r["model"]["independent_service_replies"][method];
        assert_eq!(reply["owner"], "reading.Meter");
        assert_eq!(reply["result"], "u8");
        assert!(reply["signature"].is_string());
        assert!(r["given"].as_array().unwrap().iter().any(|x| x.as_str().unwrap().contains("Provider safety")));
        for c in r["claims"].as_array().unwrap() {
            assert_eq!(c["kernels"], serde_json::json!({"new":"accepted","proved":"accepted"}));
        }
    }
    assert_eq!(row("limit")["claims"][1]["role"], "postcondition_if_returned");
    for (name, index) in [("strict", 1), ("plus", 0), ("over", 0), ("repeat", 1)] {
        let r = row(name);
        let claim = &r["claims"][index];
        assert_eq!(claim["verdict"], "open", "{r}");
        assert_eq!(claim["kernels"], serde_json::json!({"new":"not_run","proved":"not_run"}));
        assert!(!r["why"].as_array().unwrap().is_empty());
    }
    let unsupported = row("fallback");
    assert_eq!(unsupported["verdict"], "unknown", "{unsupported}");
    assert!(unsupported["why"][0]["message"].as_str().unwrap().contains("unsupported fails"));
    assert_eq!(unsupported["kernels_if_no_claims"], serde_json::json!({"new":"not_run","proved":"not_run"}));
    for (test, reason) in
        [("two providers", ""), ("arguments", ""), ("strict bound", "ensures_violation"), ("added", "integer_overflow"), ("overflow", "integer_overflow")]
    {
        let mut cmd = blood();
        cmd.current_dir(&package).arg("--db").arg(root.join("store")).args(["--json", "test", "--engine", "vm", "-k", test]);
        let answer: Value = serde_json::from_slice(&execute(&mut cmd, i32::from(!reason.is_empty())).stdout).unwrap();
        assert_eq!(answer["choices"][0]["observation"]["detail"], reason, "{answer}");
    }
}

#[test]
#[ignore = "uses Blood, Docker and the pinned AnTT image"]
fn lineage_keeps_timing_out_of_replay() {
    use sha2::{Digest, Sha256};
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    let package = copy(root);
    let file = package.join("amount.blood");
    let source = r#"namespace amount
pub fn minus(x: u8, n: u8) -> u8 requires n <= x ensures { r => r <= x } { x - n }
pub fn use_it(x: u8, n: u8) -> u8 requires n <= x ensures { r => r <= x } { minus(x, n) }
"#;
    fs::write(&file, source).unwrap();
    let run = |action: &str, evidence: &str, record: &str, exit| {
        let mut cmd = Command::new(BOX);
        cmd.arg(action).arg(&package);
        if action == "build" {
            cmd.arg("--out");
        }
        cmd.arg(root.join(evidence)).args(["--only", "amount.use_it", "--json", "--record"]).arg(root.join(record));
        execute(&mut cmd, exit)
    };
    let sha = |file: PathBuf| format!("{:x}", Sha256::digest(fs::read(file).unwrap()));
    let inspect = |record: &str, status: &str, evidence: &str| {
        let dir = root.join(record);
        let timing = read(dir.join("timing.json"));
        assert_eq!(timing["lineage_sha256"], sha(dir.join("lineage.json")));
        assert_eq!(timing["invocation_sha256"], sha(dir.join("invocation.json")));
        assert!(timing.get("argv").is_none());
        assert_eq!(read(dir.join("invocation.json"))["argv"][1], timing["command"]);
        assert_eq!(timing["status"], status);
        assert_eq!(timing["command"], if status == "fresh" { "build" } else { "verify" });
        assert_eq!(timing["limits"]["kernel_jobs"], 1);
        let mut offset = 0;
        let mut definitions = 0;
        for span in timing["spans"].as_array().unwrap() {
            assert_eq!(span["start_offset_ns"], offset);
            let mut last = offset;
            offset += span["wall_ns"].as_u64().unwrap();
            if span["phase"] == "check_definition" {
                definitions += 1;
                assert_eq!(span["function"], "amount.use_it");
                let ops = span["operations"].as_array().unwrap();
                assert_eq!(ops.iter().map(|op| op["phase"].as_str().unwrap()).collect::<Vec<_>>(), ["lower_model", "write_project", "kernel_replay"]);
                for op in ops {
                    let start = op["start_offset_ns"].as_u64().unwrap();
                    assert!(start >= last, "{op}");
                    last = start + op["wall_ns"].as_u64().unwrap();
                    assert!(last <= offset, "{op}");
                    assert_eq!(op["status"], "ok");
                }
                let replay = &ops[2];
                let expected = if evidence == "new" { vec!["counter_safe_use_it"] } else { vec!["safe_use_it", "post_use_it"] };
                assert_eq!(replay["goals"], serde_json::json!(expected));
                assert_eq!(replay["lib_bytes"], fs::metadata(root.join(evidence).join("amount.use_it/src/Lib.antt")).unwrap().len());
                assert!(replay["image"].as_str().unwrap().starts_with("sha256:"));
            }
        }
        assert_eq!(definitions, 1);
        assert_eq!(timing["wall_ns"], offset);
        let lineage = read(dir.join("lineage.json"));
        let basis = &lineage["basis"];
        assert_eq!(basis["box_executable_sha256"], sha(PathBuf::from(BOX)));
        assert_eq!(basis["selected"], serde_json::json!(["amount.use_it"]));
        assert_eq!(basis["report_sha256"], sha(root.join(evidence).join("report.json")));
        assert_eq!(basis["files_sha256"], sha(root.join(evidence).join("files.json")));
        assert_eq!(basis["visible_blood_sources"]["amount.blood"], sha(file.clone()));
        let callers = basis["direct_callers_sha256"]["amount.minus"].as_str().unwrap();
        let raw = dir.join("callers").join(format!("{callers}.json"));
        let query = &read(dir.join("invocation.json"))["caller_requests"]["amount.minus"];
        assert_eq!(query["stdout_sha256"], callers);
        assert_eq!(query["argv"][7], "amount.minus");
        assert_eq!(query["environment_overrides"]["BLOOD_NO_VERDICT_CACHE"], "1");
        assert_eq!(sha(raw.clone()), callers);
        assert_eq!(read(raw)["callers"][0]["binding"], "amount.use_it");
        assert_eq!(basis["call_site_discharge"], "unresolved");
        lineage
    };
    let first = run("build", "old", "first", 0);
    let before = inspect("first", "fresh", "old");
    let claims = &before["functions"][0]["claims"];
    let clauses = &before["functions"][0]["model"]["clauses"];
    assert_eq!(clauses[0]["status"], "assumption");
    assert_eq!(clauses[0]["caller_discharge"], "unresolved");
    assert_eq!(clauses[1]["status"], "proved_together");
    assert_eq!(clauses[1]["group"]["evidence_sha256"], claims[1]["evidence_sha256"]);
    assert_eq!(claims[0]["role"], "safety");
    assert_eq!(claims[1]["role"], "postcondition");
    assert_eq!(claims[1]["kernels"], serde_json::json!({"new":"accepted","proved":"accepted"}));
    assert_ne!(claims[0]["evidence_sha256"], claims[1]["evidence_sha256"]);
    let same = run("verify", "old", "second", 0);
    assert_eq!(first.stdout, same.stdout);
    assert_eq!(before, inspect("second", "replayed", "old"));
    assert!(!root.join("old/timing.json").exists());
    run("verify", "old", "old/nested", 2);
    assert!(!root.join("old/nested").exists());
    // The same answers are possible for a different package.
    let unrelated = package.join("words.blood");
    let original = fs::read_to_string(&unrelated).unwrap();
    fs::write(&unrelated, format!("{original}\n")).unwrap();
    run("verify", "old", "different-input", 2);
    assert!(!root.join("different-input").exists());
    run("build", "changed", "fourth", 0);
    let changed = inspect("fourth", "fresh", "changed");
    assert_eq!(before["basis"]["verdicts_sha256"], changed["basis"]["verdicts_sha256"]);
    assert_ne!(before["binding_sha256"], changed["binding_sha256"]);
    let again = &changed["functions"][0]["claims"][1];
    let same_clause = &changed["functions"][0]["model"]["clauses"][1];
    assert_eq!(clauses[1]["clause_sha256"], same_clause["clause_sha256"]);
    assert_ne!(clauses[1]["group"]["evidence_sha256"], same_clause["group"]["evidence_sha256"]);
    assert_eq!(claims[1]["statement_sha256"], again["statement_sha256"]);
    assert_ne!(claims[1]["evidence_sha256"], again["evidence_sha256"]);
    fs::write(&unrelated, original).unwrap();
    fs::write(&file, source.replace(" requires n <= x ensures { r => r <= x }", "")).unwrap();
    run("verify", "old", "stale", 2);
    assert!(!root.join("stale").exists());
    run("build", "new", "third", 1);
    let after = inspect("third", "fresh", "new");
    assert_eq!(after["functions"][0]["model"]["clauses"], serde_json::json!([]));
    assert_ne!(after["binding_sha256"], before["binding_sha256"]);
    let new = &after["functions"][0]["claims"];
    assert_eq!(new.as_array().unwrap().len(), 1);
    assert_eq!(new[0]["role"], "safety");
    assert_eq!(new[0]["verdict"], "refuted");
    assert_eq!(new[0]["kernels"]["new"], "accepted"); // Acceptance of the counterexample.
    assert_ne!(new[0]["statement_sha256"], claims[0]["statement_sha256"]);
}
