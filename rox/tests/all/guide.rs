//! The guide shows the programs in `examples/guide`, as they stand there.
use std::path::Path;

#[test]
fn the_guide_shows_the_programs() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let guide = std::fs::read_to_string(root.join("GUIDE.md")).unwrap();
    let shown: Vec<&str> = guide.split("```rust\n").skip(1).map(|block| block.split("```").next().unwrap()).collect();
    let names = ["first", "repaired", "rule", "wrong", "account", "largest", "ends", "unchecked", "till/src/lib", "shop/src/lib"];
    let files = names.map(|name| std::fs::read_to_string(root.join(format!("examples/guide/{name}.rs"))).unwrap());
    assert_eq!(shown, files);
}
