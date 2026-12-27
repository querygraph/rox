//! What build scripts say, and files that a file includes.

use crate::Folder;
use rox::conditions::settled;
use rox::krate::{Crate, find_own, find_with};
use rox::report::Report;
use rox::scripts::{included, read};
use rox::source::{string, text};
use std::path::Path;

fn filled(files: &[(&str, &str)]) -> Folder {
    let folder = Folder::default();
    files.iter().for_each(|(path, code)| drop(folder.write(path, code)));
    folder
}

#[test]
fn what_cargo_says_of_the_scripts() {
    let messages = r#"{"reason":"compiler-artifact","package_id":"a 1"}
{"reason":"build-script-executed","package_id":"a 1","linked_libs":[],"cfgs":["fast","kind=\"new\""],"env":[],"out_dir":"/t/x86_64-unknown-linux-gnu/debug/build/a/out"}
{"reason":"build-script-executed","package_id":"a 1","linked_libs":[],"cfgs":["mac"],"env":[],"out_dir":"/t/debug/build/a/out"}
not JSON"#;
    let said = read(messages);
    assert_eq!(said.len(), 1);
    assert_eq!(
        (said["a 1"].cfgs.clone(), said["a 1"].out.as_path()),
        (vec!["fast".to_string(), "kind=\"new\"".to_string()], Path::new("/t/x86_64-unknown-linux-gnu/debug/build/a/out"))
    );

    let features = ["cfg:fast".to_string(), "cfg:kind=\"new\"".to_string(), "slow".to_string()];
    // A script can set a feature too.
    let set = ["cfg:feature=\"quick\"".to_string()];
    assert_eq!(string(&settled(&text("#[cfg(feature = \"quick\")] a;"), &set, &Default::default())).trim(), "a;");
    let code = "#[cfg(fast)] a; #[cfg(not(fast))] b; #[cfg(kind = \"new\")] c; #[cfg(kind = \"old\")] d; #[cfg(slow)] e;";
    assert_eq!(string(&settled(&text(code), &features, &Default::default())).split_whitespace().collect::<Vec<_>>(), ["a;", "c;"]);
}

#[test]
fn an_included_file_goes_on_one_line() {
    let files = [
        ("src/more.rs", "// Says\nfn a() {\n  1 /* one */ + 2 }\n"),
        ("out/more.rs", "fn a() { 1 + 2 }"),
        ("out/made.rs", "[1,\n 2]"),
        ("src/long.rs", "const A: &str = \"a\nb\";"),
        ("src/sum.rs", "1 + 2"),
        ("src/leads.rs", "mod x;"),
    ];
    let folder = filled(&files);
    let of = |code: &str| string(&included(&text(code), &folder.0.join("src/lib.rs"), Some(&folder.0.join("out"))).0);
    assert_eq!(of("fn b() {}\ninclude!(\"more.rs\");\nfn c() {}"), "fn b() {}\nfn a() { 1 + 2 }\nfn c() {}");
    assert_eq!(of("static A: [u8; 2] = include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));"), "static A: [u8; 2] = ([1, 2]);");
    assert_eq!(of("mod m { include!(\"more.rs\"); }"), "mod m { fn a() { 1 + 2 } }");
    assert_eq!(
        of("macro_rules! m { () => { a(); include!(concat!(env!(\"OUT_DIR\"), \"/more.rs\")); } }"),
        "macro_rules! m { () => { a(); fn a() { 1 + 2 } } }"
    );
    assert_eq!(of("fn n() -> u8 { include!(\"sum.rs\") * 2 }"), "fn n() -> u8 { (1 + 2) * 2 }");
    // In a macro's rules, the path is from the file that calls it.
    let rules = "macro_rules! m { () => { include!(\"more.rs\"); } }";
    assert_eq!(of(rules), rules);
    // Not one that isn't there, that would move lines, that leads to files next to it, or that has an attribute, which is about all of it.
    for same in
        ["include!(\"none.rs\");", "include!(\"long.rs\");", "include!(\"leads.rs\");", "#[cfg(unix)] include!(\"more.rs\");", "include_str!(\"more.rs\")"]
    {
        assert_eq!(of(same), same);
    }
}

/// Cargo has to be able to build for Rattle's target here. If not, Rox says so.
#[test]
fn a_script_decides_what_is_there() {
    let script = "fn main() { println!(\"cargo:rustc-cfg=fast\"); let out = std::env::var(\"OUT_DIR\").unwrap(); std::fs::write(out + \"/made.rs\", \"fn made() {}\").unwrap(); }";
    let code = "#![allow(unexpected_cfgs)] #[cfg(fast)] mod extra; #[cfg(fast)] fn quick() {} include!(concat!(env!(\"OUT_DIR\"), \"/made.rs\"));";
    let about = "[package]\nname = \"scripted\"\nversion = \"1.0.0\"\nedition = \"2021\"\n[workspace]\n";
    let files = [("Cargo.toml", about), ("build.rs", script), ("src/lib.rs", code), ("src/extra.rs", "fn more() {}")];
    let folder = filled(&files);
    folder.write("Cargo.lock", "version = 4\n\n[[package]]\nname = \"scripted\"\nversion = \"1.0.0\"\n");
    match find_with(&folder.0, &Default::default(), true) {
        Ok(of) => {
            assert!(of.script && of.out.is_some());
            assert_eq!(of.features, ["cfg:fast"]);
            assert_eq!(of.generated.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["made.rs"]);
            assert!(!of.beside.iter().any(|(name, _)| name.contains("made")));
            assert!(string(&of.files[0].1).ends_with("fn quick() {} fn made() {}"));
            // A module that the script turns on is a file of the crate only with the script. A list of a file's functions can be
            // asked for either way, and names the files that a check with the same choice reads.
            let names = |of: &Crate| of.texts().map(|(name, _)| name.clone()).collect::<Vec<_>>();
            assert!(names(&of).contains(&"extra.rs".to_string()), "{:?}", names(&of));
            assert_eq!(names(&find_own(&folder.0, &Default::default(), true).unwrap()), names(&of));
            let plain = find_own(&folder.0, &Default::default(), false).unwrap();
            assert!(!names(&plain).contains(&"extra.rs".to_string()), "{:?}", names(&plain));
            assert_eq!(names(&plain), names(&find_with(&folder.0, &Default::default(), false).unwrap()));
        }
        Err(why) => assert!(why.0.contains("rustup target add"), "{}", why.0),
    }
}

#[test]
fn a_macro_that_writes_modules_is_opened() {
    let folder = Folder::default();
    folder.write("src/lib.rs", "#[macro_use]\nmod root;\nroot!();\nother!();\nfn a() {}");
    folder
        .write("src/root.rs", "macro_rules! root { () => {\n  /// Says\n  pub mod b;\n #[cfg(windows)] mod c; } }\nmacro_rules! other { () => { fn d() {} } }");
    folder.write("src/b.rs", "");
    let of = find_with(&folder.0.join("src/lib.rs"), &Default::default(), false).unwrap();
    assert_eq!(of.files.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["lib.rs", "root.rs", "b.rs"]);
    assert_eq!(string(&of.files[0].1), "#[macro_use]\nmod root;\npub mod b;\nother!();\nfn a() {}");
    // Which one it is can depend on a `cfg`, and two are too many.
    let of = |second: &str| {
        folder.write(
            "src/lib.rs",
            &format!("#[cfg(windows)] macro_rules! mods {{ () => {{ mod c; }} }}\n{second} macro_rules! mods {{ () => {{ mod b; }} }}\nmods!();"),
        );
        string(&find_with(&folder.0.join("src/lib.rs"), &Default::default(), false).unwrap().files[0].1).ends_with("\nmod b;")
    };
    assert!(of("#[cfg(unix)]"));
    assert!(!of("macro_rules! mods { () => { mod c; } }"));
}

/// A hash, or a copy, is of the file as it is saved.
#[test]
fn what_is_saved_stays_known() {
    let folder = filled(&[("src/lib.rs", "fn a() {}\ninclude!(\n  \"b.rs\"\n);\nfn c() {}"), ("src/b.rs", "fn b() {}")]);
    let of = find_with(&folder.0.join("src/lib.rs"), &Default::default(), false).unwrap();
    assert_eq!(string(&of.files[0].1), "fn a() {}\nfn b() {}\n\n\nfn c() {}");
    assert_eq!(string(&of.own_texts().next().unwrap().1), "fn a() {}\ninclude!(\n  \"b.rs\"\n);\nfn c() {}");
    assert_eq!(of.beside.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(), ["b.rs"]);
    let changed = of.with_files(&[("lib.rs".to_string(), text("fn a() {}\nfn b() {}\n\n\nfn d() {}\n// more"))]);
    assert_eq!(string(&changed.own_texts().next().unwrap().1), "fn a() {}\ninclude!(\n  \"b.rs\"\n);\nfn d() {}\n// more");
    // If that line changed, all that it stands for goes with it.
    let changed = of.with_files(&[("lib.rs".to_string(), text("fn a() {}\nfn b2() {}\n\n\nfn c() {}"))]);
    assert_eq!(string(&changed.own_texts().next().unwrap().1), "fn a() {}\nfn b2() {}\n\n\nfn c() {}");
}

/// What a script set isn't a feature of the crate, and whoever reads a report compares those with Cargo's.
#[test]
fn a_report_keeps_them_apart() {
    let features = ["std", "cfg:fast", "cfg:feature=\"quick\""].map(str::to_string);
    let report = Report::new(String::new(), &features, Default::default());
    assert_eq!((report.features, report.cfgs), (vec!["std".to_string()], vec!["fast".to_string(), "feature=\"quick\"".to_string()]));
}
