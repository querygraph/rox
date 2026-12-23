//! For work on Rox: the conditions that stay in the marked text of the crates that a project uses, as `leftover PROJECT`.
use rox::source::{Kind, string, tokens};
fn main() {
    let project = std::env::args().nth(1).expect("PROJECT");
    let top = rox::krate::find(std::path::Path::new(&project), &Default::default()).unwrap_or_else(|e| panic!("{}", e.0));
    for of in top.closure() {
        for (name, text) in &of.files {
            let file = rox::file::File::new(name, text, &of);
            let (items, whole) = (tokens(&file.text), string(&file.text));
            let lines: Vec<&str> = whole.lines().collect();
            for i in 2..items.len() {
                if items[i].is_in(&["cfg", "cfg_attr"]) && items[i].kind != Kind::Text && items[i - 1].is_in(&["[", "!"]) && items[i - 2].is_in(&["#", "!"]) {
                    let line = file.line(items[i].start);
                    println!("{} {name}:{line} {}", of.name, lines.get(line - 1).unwrap_or(&"").trim());
                }
            }
        }
    }
}
