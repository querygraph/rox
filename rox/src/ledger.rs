//! What stands between a list of crates and their proofs, by how much waits for each cause.
//!
//! A crate that Rox stops on gives no answer for any of its functions, and the crates that use it lose what needs it. So the
//! causes are counted by the functions behind them: the one with the most is the next to work on, and the counts fall as Rox learns.
//! It reads the lines that `rox-dev copies` writes.

use serde_json::Value;
use std::collections::BTreeMap;

/// A cause without the names that make it one crate's: `this needs `a` and `b`, and ..: why` becomes `needs a crate without a verdict: why`.
pub(crate) fn cause(stop: &str) -> String {
    let said = stop.split_once(' ').filter(|(place, _)| place.contains(':')).map_or(stop, |(_, said)| said);
    if let Some((_, why)) = said.split_once("Rox can't leave it out: ") {
        return format!("something here needs a crate without a verdict, and {}", unnamed(why));
    }
    unnamed(said)
}

/// The text with `..` for each name in backticks.
pub(crate) fn unnamed(text: &str) -> String {
    text.split('`').enumerate().map(|(i, part)| if i % 2 == 1 { "`..`" } else { part }).collect()
}

/// The crates that a stop waits for, if it names them.
fn waited_for(stop: &str) -> Vec<String> {
    let Some(needs) = stop.split_once("this needs ").and_then(|(_, rest)| rest.split_once(", and Rox")).map(|(needs, _)| needs) else { return vec![] };
    needs.split('`').skip(1).step_by(2).map(|name| name.split(' ').next().unwrap_or(name).replace('-', "_")).collect()
}

fn ranked(counts: BTreeMap<String, (u64, Vec<String>)>, line: impl Fn(&str, u64, &[String]) -> String) -> String {
    let mut all: Vec<_> = counts.into_iter().collect();
    all.sort_by(|a, b| (b.1.0, &a.0).cmp(&(a.1.0, &b.0)));
    all.iter().map(|(what, (functions, crates))| line(what, *functions, crates)).collect()
}

/// A report of the results, one JSON object a line.
pub fn causes(results: &str) -> String {
    let all: Vec<Value> = results.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
    let number = |of: &Value| of.as_u64().unwrap_or(0);
    let (mut by_cause, mut by_crate) = (BTreeMap::<String, (u64, Vec<String>)>::new(), BTreeMap::<String, (u64, Vec<String>)>::new());
    let (mut answered, mut stopped) = ([0u64; 6], [0u64; 2]);
    for each in &all {
        let (name, functions) = (each["name"].as_str().unwrap_or_default().to_string(), number(&each["before"]["functions"]));
        let Some(stop) = each["stop"].as_str() else {
            let now = &each["now"];
            let counts = [1, number(&now["functions"]), number(&now["never"]), number(&now["may"]), number(&now["safe"]), number(&now["safe_if"])];
            answered.iter_mut().zip(counts).for_each(|(sum, n)| *sum += n);
            continue;
        };
        stopped = [stopped[0] + 1, stopped[1] + functions];
        let entry = by_cause.entry(cause(stop)).or_default();
        (entry.0, _) = (entry.0 + functions, entry.1.push(name.clone()));
        for other in waited_for(stop) {
            let entry = by_crate.entry(other).or_default();
            (entry.0, _) = (entry.0 + functions, entry.1.push(name.clone()));
        }
    }
    let some = |crates: &[String]| {
        let more = if crates.len() > 3 { format!(" and {} more", crates.len() - 3) } else { String::new() };
        format!("{}{more}", crates.iter().take(3).cloned().collect::<Vec<_>>().join(", "))
    };
    let [crates, functions, never, may, safe, safe_if] = answered;
    let mut said =
        format!("{} crates. {crates} have answers: {functions} functions, {never} never panic, {may} may panic, {safe} safe, {safe_if} safe if.\n", all.len());
    said +=
        &format!("{} stopped, with {} functions and no answer for any of them.\n\nWhat stopped them, by the functions that wait:\n", stopped[0], stopped[1]);
    said += &ranked(by_cause, |cause, functions, crates| format!("{functions:>7} in {:>3} ({}): {cause}\n", crates.len(), some(crates)));
    said += "\nThe crates without a verdict that they wait for:\n";
    said + &ranked(by_crate, |other, functions, crates| format!("{functions:>7} in {:>3} wait for {other} ({})\n", crates.len(), some(crates)))
}
