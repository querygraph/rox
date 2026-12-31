//! The landing page, installation chapter, transcript and proof downloads.
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap().to_path_buf()
}

fn page() -> String {
    std::fs::read_to_string(root().join("site/index.html")).unwrap()
}

#[test]
fn the_site_uses_the_book_chapter_and_film_captions() {
    let read = |file: &str| std::fs::read_to_string(root().join(file)).unwrap();
    let page = page();
    let install = read("site/install.html");
    let transcript = read("site/film/transcript.html");
    for (source, rendered) in [("INSTALL.md", &install), ("site/film/rox.vtt", &transcript)] {
        let digest = rox::rules::sha256(read(source).as_bytes());
        assert!(rendered.contains(&format!("Source SHA-256 {digest}")), "Regenerate {source} with editors/continuous/build-site.ts");
    }
    for id in ["rust-and-rattle", "oxcaml-and-vox", "blood-and-box", "c-and-lox"] {
        assert!(page.contains(&format!("href=\"install.html#{id}\"")), "{id}");
        assert!(install.contains(&format!("id=\"{id}\"")), "{id}");
    }
    for href in ["install.html", "film/transcript.html", "film/rox.vtt", "lessons.js"] {
        assert!(page.contains(&format!("=\"{href}\"")));
        assert!(root().join("site").join(href).is_file());
    }
    let topics = page.split("class=\"cue\" data-play=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect::<Vec<_>>();
    assert_eq!(topics.len(), 4);
    for start in topics {
        assert!(transcript.contains(&format!("href=\"rox.mp4#t={start}\"")));
    }
}

#[test]
fn installed_command_and_editor_identify_the_same_release_without_a_toolchain() {
    let answer = std::process::Command::new(env!("CARGO_BIN_EXE_rox")).env_clear().arg("--version").output().unwrap();
    assert!(answer.status.success());
    assert!(answer.stderr.is_empty());
    assert_eq!(answer.stdout, concat!("rox ", env!("CARGO_PKG_VERSION"), "\n").as_bytes());
    for file in ["manifest.json", "package.json"] {
        let editor: serde_json::Value = serde_json::from_slice(&std::fs::read(root().join("editors/vscode").join(file)).unwrap()).unwrap();
        assert_eq!(editor["version"], env!("CARGO_PKG_VERSION"));
    }
}

/// Every version that the page offers is this one.
#[test]
fn the_page_offers_this_version() {
    let (page, version) = (page(), env!("CARGO_PKG_VERSION"));
    for (before, after) in [("/rox/v", "/"), ("/download/v", "/"), ("/tag/v", "\""), ("--tag v", " "), ("/rox-0", "-"), ("<p class=\"label\">Rox ", " ·")] {
        let found: Vec<&str> = page.lines().flat_map(|line| line.split(before).skip(1)).filter_map(|rest| rest.split_once(after)).map(|(v, _)| v).collect();
        assert!(!found.is_empty(), "{before}");
        for each in found {
            assert_eq!(each, if before == "/rox-0" { version.strip_prefix('0').unwrap() } else { version }, "{before}");
        }
    }
}

/// Releases that are out ask this page's site for the prover, so its parts have to stay.
#[test]
fn the_page_has_the_prover() {
    let page = page();
    for key in ["file", "sha256", "rattle"] {
        assert!(page.contains(grotto_prover::told(key)), "{key}");
    }
    for part in grotto_prover::RECIPE["parts"].as_array().unwrap() {
        assert!(page.contains(&format!("href=\"{}\"", part.as_str().unwrap())));
    }
}

/// What the page shows of programs and answers stands in the guide, letter for letter.
#[test]
fn the_page_shows_what_the_guide_shows() {
    let guide = std::fs::read_to_string(root().join("GUIDE.md")).unwrap();
    let page = page();
    let shown: Vec<String> = page.split("<pre data-guide><code>").skip(1).map(|b| b.split("</code>").next().unwrap().replace("&lt;", "<")).collect();
    assert_eq!(shown.len(), 2);
    for each in shown {
        assert!(guide.contains(&each), "{each}");
    }
}

/// Each link within the page leads somewhere, and each file that `site` should have is there.
#[test]
fn the_links_of_the_page_lead_somewhere() {
    let page = page();
    for link in page.split("href=\"").chain(page.split("src=\"")).filter_map(|rest| rest.split('"').next()) {
        if let Some(name) = link.strip_prefix('#') {
            assert!(page.contains(&format!("id=\"{name}\"")), "{link}");
        } else if link.starts_with("fonts/") || link.starts_with("rox-") && !link.starts_with("rox-rattle") {
            assert!(root().join("site").join(link).exists(), "{link}");
        }
    }
}

#[test]
fn preview_shows_a_loss_and_recovery_with_one_question_still_open() {
    let read = |name: &str| {
        let file = format!("continuous/{name}.json");
        assert!(page().contains(&format!("href=\"{file}\"")));
        std::fs::read_to_string(root().join("site").join(file)).unwrap()
    };
    let (before, broken, repaired) = (read("before"), read("broken"), read("repaired"));
    let loss = rox::compare::compare(&before, &broken).unwrap();
    assert!(!loss.passed);
    assert_eq!(loss.lost, 2);
    assert!(loss.changes.iter().all(|change| change.function == "half"));
    assert!(rox::compare::compare(&before, &repaired).unwrap().passed);
    let work = rox::work::work(&repaired).unwrap();
    assert_eq!(work["items"].as_array().unwrap().len(), 1);
    assert_eq!(work["items"][0]["function"], "next");
}
