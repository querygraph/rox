//! For work on Rox: what is left out of the crates of a project, without the prover. Say which crates have no verdict, and which places
//! are refused, as `FILE:LINE`:
//!
//!     lost PROJECT CRATE [MISSING..] [FILE:LINE..]
use rox::source::Text;
use rox::without::{Lost, without_from};
use std::sync::Arc;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let top = rox::krate::find(std::path::Path::new(&args[0]), &Default::default()).unwrap_or_else(|e| panic!("{}", e.0));
    let of = top.closure().into_iter().find(|c| c.name.split(' ').next() == Some(&args[1])).unwrap_or_else(|| Arc::new(top));
    let gone = &args[2..];
    let missing: Vec<(String, Vec<rox::without::Source>)> = of
        .uses
        .iter()
        .filter(|(name, c)| c.root.is_empty() || !c.unread.is_empty() || gone.contains(name))
        .map(|(name, c)| (name.clone(), rox::check::sources(c)))
        .collect();
    println!(
        "{} without {:?}, of {:?}",
        of.name,
        missing.iter().map(|(n, s)| (n, s.len())).collect::<Vec<_>>(),
        of.uses.iter().map(|(n, _)| n).collect::<Vec<_>>()
    );
    let on: Vec<(String, Text)> = of
        .files
        .iter()
        .map(|(n, t)| (n.clone(), rox::conditions::unwrapped(&rox::conditions::settled(t, &of.features, of.wrappers()), of.hands_on())))
        .collect();
    let files: Vec<(&str, &[char])> = on.iter().map(|(n, t)| (n.as_str(), t.as_slice())).collect();
    let refused: Vec<(String, usize)> = gone
        .iter()
        .filter_map(|each| {
            let (file, line) = each.rsplit_once(':')?;
            let text = files.iter().find(|(n, _)| *n == file)?.1;
            let start: usize = text.split_inclusive(|&c| c == '\n').take(line.parse::<usize>().ok()?.checked_sub(1)?).map(<[char]>::len).sum();
            Some((file.to_string(), start + text[start..].iter().take_while(|c| c.is_whitespace()).count() + 4))
        })
        .collect();
    match without_from(&files, &missing, &refused, Lost::default(), &|name| rox::source::get(&of.uses, name).map(rox::check::own_sources).unwrap_or_default()) {
        Ok(found) => {
            let total: usize = files.iter().map(|(_, t)| t.len()).sum();
            let cut: usize = found.cuts.iter().flat_map(|(_, c)| c).map(|(a, b)| b - a).sum();
            println!("cut {cut} of {total}, {} set aside\nnames {:?}\nmethods {:?}", found.asides.len(), found.lost.names, found.lost.methods);
            for (file, each) in &found.lost.imports {
                println!("{file} lost names {:?} items {:?} methods {:?}", each.names, each.items, each.methods);
            }
            for (file, cuts) in &found.cuts {
                let text = files.iter().find(|(n, _)| n == file).map(|(_, t)| *t).unwrap_or_default();
                for (from, to) in cuts {
                    let words: String = text[*from..*to].iter().collect();
                    println!("{file}: {}", words.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect::<String>());
                }
            }
        }
        Err(stop) => {
            let text = files.iter().find(|(n, _)| *n == stop.file).map(|(_, t)| *t).unwrap_or_default();
            let line = text[..stop.offset].iter().filter(|c| **c == '\n').count() + 1;
            println!("stop {} line {line}: {}\n  {}", stop.file, stop.why, text[stop.offset..(stop.offset + 200).min(text.len())].iter().collect::<String>());
        }
    }
}
