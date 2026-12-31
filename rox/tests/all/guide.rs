//! The guide uses the shipped Rust examples and the four lesson projects.
use std::path::Path;

#[test]
fn installation_is_one_complete_chapter() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let install = std::fs::read_to_string(root.join("INSTALL.md")).unwrap();
    let heading = "# Install the four toolchains\n";
    assert!(install.starts_with(heading));
    assert_eq!(guide.matches(heading).count(), 1);
    assert!(guide.contains(&format!("{install}\n# Install Rox from source\n")));
    assert!(install.contains(&format!("/tag/v{})", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn the_guide_shows_the_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let shown: Vec<&str> = guide.split("```rust\n").skip(1).map(|block| block.split("```").next().unwrap()).collect();
    let names = ["first", "repaired", "rule", "wrong", "account", "largest", "ends", "unchecked", "till/src/lib", "shop/src/lib"];
    let mut files = names.map(|name| std::fs::read_to_string(root.join(format!("examples/guide/{name}.rs"))).unwrap()).to_vec();
    files.push(std::fs::read_to_string(root.join("examples/lessons/rust/src/lib.rs")).unwrap());
    assert_eq!(shown, files);
}

#[test]
fn the_four_lessons_use_the_files_in_the_book() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let read = |file: &str| std::fs::read_to_string(root.join("examples/lessons").join(file)).unwrap();
    for (language, file) in [("ocaml", "oxcaml/postage/rate.ml"), ("toml", "oxcaml/rox.toml")] {
        assert!(guide.contains(&format!("```{language}\n{}```", read(file))));
    }
    let ring = read("blood/ring/ring.blood");
    let next = ring.split("pub fn next").nth(1).unwrap().split_once("\n}").unwrap().0;
    assert!(guide.contains(&format!("```blood\npub fn next{next}\n}}\n```")));
    let cpp = read("cpp/bridge/under.cpp");
    let under = cpp.lines().filter_map(|line| line.strip_prefix("    ")).collect::<Vec<_>>().join("\n");
    assert!(guide.contains(&format!("```cpp\n{under}\n```")));
    for name in ["walkthrough", "grid", "rust", "oxcaml", "blood", "unknown", "cpp", "cpp-replay", "review"] {
        let path = format!("docs/book/screens/{name}.png");
        assert!(guide.contains(&format!("]({path})")));
        assert!(std::fs::read(root.join(path)).unwrap().starts_with(b"\x89PNG\r\n\x1a\n"));
    }
}
