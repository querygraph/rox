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
    // The language sites link straight to these cards, including on a phone.
    for (card, id) in [("rust", "rust-and-rattle"), ("oxcaml", "oxcaml-and-vox"), ("blood", "blood-and-box"), ("cpp", "c-and-lox")] {
        let anchor = format!("id=\"{card}\"");
        assert_eq!(page.matches(&anchor).count(), 1, "{card}");
        let lesson = page.split_once(&anchor).unwrap().1.split_once("</article>").unwrap().0;
        assert!(lesson.contains(&format!("href=\"install.html#{id}\"")), "{card}");
        assert!(lesson.contains("href=\"film/rox.mp4#t="), "{card}");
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
fn the_release_page_leads_from_the_film_to_the_limits_of_a_proof() {
    let page = page();
    let mut rest = page.as_str();
    for id in ["film", "install", "lessons", "guide", "review", "covers", "together", "files"] {
        let heading = format!("<section id=\"{id}\">");
        rest = rest.split_once(&heading).unwrap_or_else(|| panic!("Missing or misplaced section {id}")).1;
    }
    let still = std::fs::read(root().join("site/rox-editor.png")).unwrap();
    assert!(page.contains("src=\"rox-editor.png\" width=\"1920\" height=\"1080\""));
    // The PNG header gives the dimensions of the full frame, including the caption bar.
    assert_eq!(&still[16..24], [1920_u32.to_be_bytes(), 1080_u32.to_be_bytes()].concat());
    for (art, source) in [("rox-review.png", "docs/book/screens/review.png"), ("rox-cover.png", "cover/rox-cover.png")] {
        assert!(page.contains(&format!("src=\"{art}\"")));
        assert!(std::fs::read(root().join("site").join(art)).unwrap() == std::fs::read(root().join(source)).unwrap(), "{art}");
    }
    for address in ["rattle.fast/", "blood.fast/", "querygraph.github.io/vox/", "rattle.fast/rat", "den.rattle.fast/"] {
        assert!(page.contains(&format!("href=\"https://{address}\"")), "{address}");
    }
    let version = env!("CARGO_PKG_VERSION");
    let base = format!("https://github.com/querygraph/rox/releases/download/v{version}/rox-{version}-");
    for name in ["guide.epub", "film.mp4", "examples.zip", "sources.tar.gz", "notices.tar.gz", "captions.srt", "captions.vtt"] {
        assert!(page.contains(&format!("href=\"{base}{name}\"")), "{name}");
    }
    let assets = page.split("<div class=\"asset\"").skip(1);
    assert!(assets.clone().count() >= 2);
    let header = page.split_once("</header>").unwrap().0;
    assert_eq!(header.matches(".vsix\"").count(), assets.clone().count());
    let mut platforms = std::collections::BTreeSet::new();
    for item in assets {
        let row = item.split_once("</div>").unwrap().0;
        let target = row.split_once("id=\"").unwrap().1.split_once('"').unwrap().0;
        assert!(platforms.insert(target), "Duplicate platform {target}");
        let link = format!("href=\"{base}{target}.vsix\"");
        assert!(row.contains(&link) && header.contains(&link), "{target}");
        let digest = row.split_once("<code>").unwrap().1.split_once("</code>").unwrap().0;
        assert!(digest.len() == 64 && digest.bytes().all(|byte| byte.is_ascii_hexdigit()), "{target}");
    }
}

/// The public URLs need no live tag to check the bytes waiting for upload.
#[test]
#[ignore = "Set ROX_RELEASE_ASSETS to the folder of release downloads"]
fn staged_downloads_match_the_page() {
    use std::collections::BTreeSet;
    use std::process::Command;

    fn member(archive: &Path, file: &str) -> Vec<u8> {
        let (tool, flags) = if archive.extension().unwrap() == "gz" { ("tar", "-xOzf") } else { ("unzip", "-p") };
        let output = Command::new(tool).arg(flags).arg(archive).arg(file).output().unwrap();
        assert!(output.status.success(), "Cannot read {file} in {}", archive.display());
        output.stdout
    }

    let folder = PathBuf::from(std::env::var_os("ROX_RELEASE_ASSETS").expect("Set ROX_RELEASE_ASSETS"));
    let page = page();
    let version = env!("CARGO_PKG_VERSION");
    let prefix = format!("href=\"https://github.com/querygraph/rox/releases/download/v{version}/");
    let links: BTreeSet<_> = page.split(&prefix).skip(1).map(|part| part.split_once('"').unwrap().0).collect();
    assert!(links.contains("SHA256SUMS"));
    let mut expected = links.clone();
    expected.extend(["INSTALL.md", "LICENSE", "NOTICE"]);
    let sums = std::fs::read_to_string(folder.join("SHA256SUMS")).unwrap();
    expected.remove("SHA256SUMS");
    let instructions = std::fs::read_to_string(root().join("editors/continuous/RELEASE.md")).unwrap();
    let install = std::fs::read(root().join("INSTALL.md")).unwrap();
    for line in sums.lines() {
        let (digest, file) = line.split_once("  ").expect("Expected SHA-256 and file name");
        assert!(expected.remove(file), "Unexpected or repeated file {file}");
        assert_eq!(Path::new(file).file_name().unwrap(), file);
        let path = folder.join(file);
        let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{file}: {e}"));
        assert_eq!(rox::rules::sha256(&bytes), digest, "{file}");
        // A new set of valid checksums can still describe an older setup chapter.
        if file == "INSTALL.md" {
            assert!(bytes == install, "Stale {file}");
        } else if file == format!("rox-{version}-examples.zip") {
            assert!(member(&path, &format!("rox-{version}-examples/INSTALL.md")) == install, "Stale INSTALL.md in {file}");
        } else if file == format!("rox-{version}-sources.tar.gz") {
            let editor = format!("rox-{version}-sources/editor");
            assert!(member(&path, &format!("{editor}/INSTALL.md")) == install, "Stale INSTALL.md in {file}");
            assert!(member(&path, &format!("{editor}/GUIDE.md")) == std::fs::read(root().join("GUIDE.md")).unwrap(), "Stale GUIDE.md in {file}");
        }
        if !file.ends_with(".vsix") {
            continue;
        }
        let name = file.strip_prefix(&format!("rox-{version}-")).unwrap().strip_suffix(".vsix").unwrap();
        let row = page.split_once(&format!("<div class=\"asset\" id=\"{name}\">")).unwrap().1.split_once("</div>").unwrap().0;
        assert!(row.contains(&format!("<code>{digest}</code>")), "{file}");
        assert!(row.contains(&format!("{:.1} MiB", bytes.len() as f64 / 1_048_576.0)), "{file}");
        assert!(member(&path, "extension/INSTALL.md") == install, "Stale INSTALL.md in {file}");
        let source: serde_json::Value = serde_json::from_slice(&member(&path, "extension/rox/sources.json")).unwrap();
        assert_eq!(source["platform"], name);
        assert_eq!(source["version"], version);
        let vox = source["revisions"]["vox"].as_str().unwrap();
        assert!(vox.len() == 40 && instructions.contains(vox), "Wrong Vox revision in {file}");
    }
    assert!(expected.is_empty(), "Missing from SHA256SUMS: {expected:?}");
    for item in std::fs::read_dir(folder).unwrap() {
        let file = item.unwrap().file_name();
        let file = file.to_str().unwrap();
        assert!(links.contains(file) || matches!(file, "INSTALL.md" | "LICENSE" | "NOTICE"), "Unlisted download {file}");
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
