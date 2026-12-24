//! For work on Rox: the methods of a crate whose call could reach another one in Rattle. See `through.rs`.
//!
//!     unlike FOLDER..
//!
//! This reads all files of each folder, also those that a `cfg` leaves out.
use std::path::Path;

fn read(at: &Path, found: &mut Vec<Vec<rox::source::Token>>) {
    for each in std::fs::read_dir(at).into_iter().flatten().flatten().map(|each| each.path()) {
        if each.is_dir() {
            read(&each, found);
        } else if each.extension().is_some_and(|end| end == "rs") {
            let text: Vec<char> = std::fs::read_to_string(&each).unwrap_or_default().chars().collect();
            found.push(rox::source::tokens(&text));
        }
    }
}

fn main() {
    for folder in std::env::args().skip(1) {
        let mut files = vec![];
        read(Path::new(&folder), &mut files);
        let names = rox::through::unlike(&files.iter().map(Vec::as_slice).collect::<Vec<_>>());
        println!("{folder}\t{}\t{}", files.len(), names.into_iter().collect::<Vec<_>>().join(" "));
    }
}
