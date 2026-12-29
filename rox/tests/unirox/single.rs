//! Controlled answers for the client tests. Live runs use a separate harness.
use super::{Path, Value, env, fs, json, sha256};

fn half(bad: bool) -> (Value, Value) {
    let mut row = json!({
        "name":"half_safe","owner":"rox","kind":"safety","units":["half"],
        "source":{"file":"src/lib.rs","line":1},"statement":"half must be safe and never panic",
        "given":["Rattle test model for x86_64-linux"],"tools":["rox","rattle"],
        "verdict":"proved","checkers":["rattle"],
        "asked":[{"text":"safe","verdict":"proved"},{"text":"never panics","verdict":"proved"}]
    });
    if bad {
        row["verdict"] = json!("open");
        row["checkers"] = json!([]);
        row["asked"][1]["verdict"] = json!("open");
        row["why"] = json!([{"message":"Division by zero when n == 0."}]);
    }
    match env::var("ROX_TEST_CASE").as_deref() {
        Ok("one-answer") => {
            row["asked"].as_array_mut().unwrap().pop();
        }
        Ok("claims-safe") => row["asked"][1]["verdict"] = json!("open"),
        _ => (),
    }
    (row, json!([{"name":"rox","sha256":"1".repeat(64)},{"name":"rattle","sha256":"2".repeat(64)}]))
}

// Vox can refute the contract in its model without invoking either kernel.
fn postage(bad: bool) -> (Value, Value) {
    let mut row = json!({
        "name":"quote_standard", "owner":"vox", "kind":"contract", "units":["quote"],
        "source":{"file":"postage/rate.ml","line":6}, "given":["valid subtotal"], "statement":"quote requires valid ensures standard",
        "verdict":"proved", "checkers":["antt-new","antt-proved"],
        "tools":["vox","ocaml","antt","antt-core"]
    });
    if bad {
        row["verdict"] = json!("refuted");
        row["tools"] = json!(["vox", "ocaml"]);
        row["checkers"] = json!([]);
        row["witness"] = json!({"inputs":{"subtotal":"5000"},"checked_by":["vox"]});
        row["why"] = json!([{"message":"standard(5000, 499) fails."}]);
        match env::var("ROX_TEST_CASE").as_deref() {
            Ok("false-kernels") => row["checkers"] = json!(["antt-new", "antt-proved"]),
            Ok("no-model-check") => row["witness"]["checked_by"] = json!([]),
            _ => (),
        }
    }
    (
        row,
        json!([{"name":"vox","sha256":"1".repeat(64)},{"name":"ocaml","blake2b256":"2".repeat(64)},
         {"name":"antt","sha256":"3".repeat(64)},{"name":"antt-core","sha256":"4".repeat(64)}]),
    )
}

pub(super) fn answer(operation: &str, project: &Path, overlay: Option<&Path>, out: &Path) -> u8 {
    type Response = fn(bool) -> (Value, Value);
    let (files, edit, target, make): (_, _, _, Response) = if project.join("src/lib.rs").is_file() {
        (["rox.toml", "src/lib.rs", "Cargo.toml"], "n / n", "x86_64-linux", half)
    } else if project.join("postage/rate.ml").is_file() {
        (["rox.toml", "postage/rate.ml", "postage/rate.mli"], "< 5001", "x86_64-macos", postage)
    } else {
        (["rox.toml", "words/words.blood", "words/package.blood"], "r != 10", "x86_64-macos", super::conditional::answer)
    };
    let input = |path: &str| {
        let file = overlay.map(|root| root.join(path)).filter(|p| p.exists()).unwrap_or_else(|| project.join(path));
        fs::read(file).unwrap()
    };
    let source = String::from_utf8(input(files[1])).unwrap();
    let bad = source.contains(edit);
    let exit = u8::from(bad);
    let inputs = files.map(|path| json!({"path":path,"sha256":sha256(&input(path))}));
    let (mut row, tools) = make(bad);
    if row["name"] == "after_post" && source.contains("r >= n") {
        row["statement"] = json!("words.after: if the function returns normally, the result satisfies ensures { r => r >= n }");
    }
    if row["name"] == "after_post" && source.contains("requires n < 100") {
        row["given"].as_array_mut().unwrap().push(json!("requires n < 100"));
    }
    let engine = row["owner"].as_str().unwrap().to_string();
    let name = row["name"].clone();
    let path = format!("{engine}/result.json");
    row["inputs"] = json!(files);
    row["artifacts"] = json!([path]);
    let artifact = serde_json::to_vec(&json!({"synthetic_test":true,"claims":[row]})).unwrap();
    let evidence = json!({
        "format":"evidence-1","synthetic_test":true,"manifest":"rox.toml","selection":[name],"claims":[row],
        "inputs":inputs, "artifacts":[{"path":path,"sha256":sha256(&artifact)}],"tools":tools,
        "calls":[{"engine":engine,"operation":"check","target":target,"units":row["units"]}]
    });
    let record = serde_json::to_vec(&evidence).unwrap();
    if operation != "replay" {
        fs::create_dir_all(out.join(engine)).unwrap();
        fs::write(out.join(path), artifact).unwrap();
        fs::write(out.join("evidence.json"), &record).unwrap();
    }
    let run = if operation == "replay" { "replayed" } else { "fresh" };
    println!(
        "{}",
        json!({"format":"rat-claims-1","operation":operation,"exit":exit,"selection":[name],"problems":[],
        "claims":[{"name":name,"run":run}],"evidence":{"path":"evidence.json","sha256":sha256(&record)}})
    );
    exit
}
