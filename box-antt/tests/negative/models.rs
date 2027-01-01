//! Exercise the same definitions without needing Blood or a kernel image.
//! These are search results only. The live test checks the actual proofs.

use super::*;
use crate::blood::{Known, settle};

mod cases;
mod edges;
use cases::CASES;

#[test]
fn failing_questions_never_pass() {
    // This fixture uses one declaration per paragraph. Only the live test
    // obtains its definition text and resolved references from Blood.
    let mut known = Known::from([("alarms.Option".into(), Err("no package definition of Option".into()))]);
    for item in include_str!("alarms.blood").split("\n\n").skip(1) {
        let mut words = item.split_whitespace();
        let (Some("pub" | "priv"), Some(kind), Some(name)) = (words.next(), words.next(), words.next()) else { panic!("unexpected fixture item {item}") };
        if kind == "layer" {
            continue;
        }
        assert!(matches!(kind, "fn" | "service"));
        let key = format!("alarms.{}", name.split('(').next().unwrap());
        assert!(known.insert(key, Ok(format!("namespace alarms;\n{}", item.trim()))).is_none());
    }
    for &(name, expected, answers, _) in CASES {
        let key = format!("alarms.{name}");
        let source = known[&key].as_ref().unwrap();
        let function = settle(&key, source, &known).unwrap_or_else(|e| panic!("{key} {e:#}"));
        let model = lower(&function);
        if expected == "unknown" {
            assert!(model.is_err_and(|e| e.to_string().contains("admits no input")), "{key}");
            continue;
        }
        let model = model.unwrap_or_else(|e| panic!("{key} {e:#}"));
        assert_eq!(model.claims.len(), answers.len(), "{key}");
        assert_eq!(proved(&model), expected == "proved", "{key}");
        for (claim, &answer) in model.claims.iter().zip(answers) {
            let actual = match &claim.cert {
                Ok(c) if c.answer.is_ok() => "proved",
                Ok(_) => "refuted",
                Err(_) => "open",
            };
            assert_eq!(actual, answer, "{key} {}", claim.id);
        }
    }
}
