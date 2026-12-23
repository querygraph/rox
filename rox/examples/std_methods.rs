//! For work on Rox: write `src/std_methods.txt`, each trait of `std` with one of its methods that takes `self`. Say where the folder
//! `library` of Rust's source is, as `rustup component add rust-src` puts it.
use rox::source::{body_or_end, closing, text, tokens};
use std::collections::BTreeSet;
use std::path::Path;

fn read(folder: &Path, found: &mut BTreeSet<String>) {
    for each in std::fs::read_dir(folder).into_iter().flatten().flatten().map(|each| each.path()) {
        let name = each.file_name().unwrap_or_default().to_string_lossy().into_owned();
        if each.is_dir() && !["tests", "benches", "sys"].contains(&name.as_str()) {
            read(&each, found);
        } else if name.ends_with(".rs") {
            let items = tokens(&text(&std::fs::read_to_string(&each).unwrap_or_default()));
            for at in (0..items.len().saturating_sub(1)).filter(|&i| items[i].is("trait") && items[i + 1].is_word()) {
                let Some(block) = body_or_end(&items, at).filter(|&b| items[b].is("{")) else { continue };
                let methods =
                    (block..closing(&items, block)).filter(|&i| items[i].is("fn") && items[i + 1].is_word() && rox::needing::takes_self(&items, i + 1));
                found.extend(methods.map(|i| format!("{} {}", items[at + 1].text, items[i + 1].text.trim_start_matches("r#"))));
            }
        }
    }
}

fn main() {
    let library = std::env::args().nth(1).expect("say where `library` is");
    let mut found = BTreeSet::new();
    for each in ["core", "alloc", "std"] {
        read(&Path::new(&library).join(each).join("src"), &mut found);
    }
    println!("{} methods", found.len());
    let place = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/std_methods.txt");
    std::fs::write(place, found.into_iter().collect::<Vec<_>>().join("\n") + "\n").unwrap();
}
