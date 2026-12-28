use rox::{status::status, work::work};
use serde_json::{Value, json};
fn pair() -> (Value, Value) {
    let h = "a".repeat(64);
    let inputs = json!({"scope":"library","target":"x86_64-linux","source_sha256":h,"recipe_sha256":h,"inputs_sha256":h,"prover_sha256":h});
    let proof = json!({"by":"den","rattle":"old","with":{}});
    let replay = json!({"format":"rat-replay-1","name":"app","version":"1","published":1,"started":6,"ended":7,"archive_sha256":h,"yanked":null,"admission":proof,
 "rattle":"new","packages":[{"name":"app","version":"1","inputs":inputs,"proved":true,"result":"proved","cached":false,"covers_code":true}]});
    let info = json!({"format":"rat-info-1","name":"app","versions":[{"version":"1","published":1,"sha256":h,"yanked":null,"proof":proof}],
 "checks":[{"version":"1","prover":{"name":"Rattle","version":"new"},"inputs":inputs,"with":{},"first":2,"last":3,"runs":2,"result":"proved"}]});
    (replay, info)
}
#[test]
fn a_timeout_cannot_clear_a_failure() {
    let (r, mut i) = pair();
    let mut c = i["checks"][0].take();
    i["checks"] = json!([]);
    assert_eq!(status(&r, &i, 0).unwrap()["status"], "no-observation");
    for (n, result) in ["proved", "failed", "unfinished", "proved"].iter().enumerate() {
        c["result"] = json!(result);
        c["first"] = json!(n + 3);
        c["last"] = json!(n + 3);
        c["runs"] = json!(1);
        i["checks"].as_array_mut().unwrap().push(c.clone());
        let got = status(&r, &i, 0).unwrap();
        assert_eq!(got["status"], *result);
        if n == 2 {
            assert_eq!(got["conclusive"]["result"], "failed");
            assert_eq!(got["last_matching_success"]["last"], 3);
        }
    }
    assert_eq!(status(&r, &i, 7).unwrap()["status"], "stale");
    i["versions"][0]["yanked"] = json!("broken");
    assert_eq!(status(&r, &i, 0).unwrap()["status"], "withdrawn");
}
#[test]
fn only_matching_library_evidence_counts() {
    let (r, i) = pair();
    for (field, new) in [
        ("/versions/0/sha256", json!("b".repeat(64))),
        ("/checks/0/inputs", Value::Null),
        ("/checks/0/inputs/scope", json!("with-tests")),
        ("/checks/0/prover/version", json!("later")),
        ("/checks/0/with", json!({"new":"2"})),
    ] {
        let mut changed = i.clone();
        *changed.pointer_mut(field).unwrap() = new;
        assert_ne!(status(&r, &changed, 0).unwrap()["status"], "proved");
    }
    let mut cached = r.clone();
    cached["packages"][0]["cached"] = json!(true);
    assert_eq!(status(&cached, &i, 0).unwrap()["status"], "replay-incomplete");
}
#[test]
fn work_keeps_the_proved_half_of_a_partial_answer() {
    let k: Value = serde_json::from_str(include_str!("verdicts.json")).unwrap();
    let list = work(&k["verdicts"].to_string()).unwrap();
    let jobs = list["items"].as_array().unwrap();
    assert_eq!(jobs[0]["verdict"], "refuted");
    assert!(!jobs.iter().any(|j| j["verdict"] == "proved"));
    assert!(jobs.iter().any(|j| j["verdict"] == "partial" && !j["preserve"].as_array().unwrap().is_empty() && !j["open"].as_array().unwrap().is_empty()));
    assert!(work(&k["report"].to_string()).is_err());
}

#[test]
fn blood_sites_never_turn_into_a_whole_function_proof() {
    let k: Value = serde_json::from_str(include_str!("verdicts.json")).unwrap();
    let mut report = k["verdicts"].clone();
    report["tool"] = json!("box");
    let text = report.to_string();
    assert!(work(&text).unwrap_err().contains("Blood"));
    assert!(rox::compare::compare(&text, &text).unwrap_err().contains("Blood"));
}

#[test]
fn replay_requires_an_admission_and_a_fresh_complete_package_graph() {
    let (mut r, mut i) = pair();
    r["admission"]["with"] = json!({"dep":"2"});
    r["admission"]["revisions"] = json!({"dep":2});
    i["versions"][0]["proof"] = r["admission"].clone();
    i["checks"][0]["with"] = json!({"dep":"2"});
    assert!(status(&r, &i, 0).is_err());
    let mut dep = r["packages"][0].clone();
    dep["name"] = json!("dep");
    dep["version"] = json!("2");
    r["packages"].as_array_mut().unwrap().push(dep);
    assert_eq!(status(&r, &i, 0).unwrap()["status"], "changed");
    i["checks"][0]["revisions"] = json!({"dep":2});
    assert_eq!(status(&r, &i, 0).unwrap()["status"], "proved");
    r["packages"][1]["inputs"]["unproved"] = json!(["fast"]);
    assert_eq!(status(&r, &i, 0).unwrap()["status"], "replay-incomplete");
    r["admission"]["by"] = Value::Null;
    assert!(status(&r, &i, 0).is_err());
}

#[test]
fn local_jobs_are_bound_to_the_selected_functions_and_check_settings() {
    let k: Value = serde_json::from_str(include_str!("verdicts.json")).unwrap();
    let mut c = k["report"].clone();
    c["refused"] = json!([]);
    c["verdicts"] = json!(grotto_verdicts::rox_check::verdicts(&c, "small 1.0", "src").unwrap());
    c["verdicts_folder"] = json!("src");
    c["program"] = json!("a".repeat(64));
    c["target"] = json!("test");
    c["features"] = json!([]);
    c["uses"] = json!([]);
    c["verification"] = json!({"rattle":"abc","prover_sha256":"b".repeat(64),"ends":true,"examples":false,"build_scripts":false});
    let text = c.to_string();
    let jobs = work(&text).unwrap();
    assert_eq!(jobs["scope"]["program"], c["program"]);
    for job in jobs["items"].as_array().unwrap() {
        let source = &job["source"];
        assert_eq!(source["sha256"], c["sources"][source["file"].as_str().unwrap()]);
    }
    assert!(rox::compare::compare(&text, &text).unwrap().passed);
    // Historical checks could embed a perfectly consistent projection of
    // the accepted rules while omitting the one that failed to translate.
    let mut previous = c.clone();
    previous["refused"] = k["report"]["refused"].clone();
    previous["verdicts"] = k["verdicts"].clone();
    assert!(work(&previous.to_string()).unwrap_err().contains("refused"));
    for bad in [json!(null), json!(false), json!([{"file":"a.rs","line":3,"message":"unsigned subtraction"}])] {
        let mut invalid = c.clone();
        invalid["refused"] = bad;
        let other = invalid.to_string();
        assert!(work(&other).is_err());
        assert!(rox::compare::compare(&text, &other).is_err());
        assert!(rox::compare::compare(&other, &text).is_err());
    }
    let mut invalid = c.clone();
    invalid["verdicts_error"] = json!("partial");
    assert!(work(&invalid.to_string()).is_err());
    invalid.as_object_mut().unwrap().remove("refused");
    assert!(work(&invalid.to_string()).is_err());
    for key in ["target", "program", "features", "uses"] {
        let mut other = c.clone();
        other[key] = json!("changed");
        assert!(rox::compare::compare(&text, &other.to_string()).is_err());
    }
    let mut changed = c.clone();
    changed["functions"][0]["promise"] = json!({"signature":"fn changed()"});
    let difference = rox::compare::compare(&text, &changed.to_string()).unwrap();
    assert!(!difference.passed);
    assert_eq!(difference.review.unwrap().len(), 1);
    assert_eq!(difference.lost, 0);
    c["verification"]["selected_file"] = json!("b.rs");
    assert!(work(&c.to_string()).is_err());
    c["verification"]["selected_file"] = json!("a.rs");
    assert!(work(&c.to_string()).is_ok());
    c["verdicts"]["functions"][0]["function"] = json!("another");
    assert!(work(&c.to_string()).is_err());
}
