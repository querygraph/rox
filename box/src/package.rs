//! A Blood package on disk: its folder, its name, and the files that are its own.

use crate::Unavailable;
use std::path::{Path, PathBuf};

/// A folder with a `package.blood`.
#[derive(Clone, Debug)]
pub struct Package {
    pub folder: PathBuf,
    pub name: String,
    /// Empty if `package.blood` gives none.
    pub version: String,
    /// Its Blood files, tests too, each by its path from the folder with `/`, in the order of those paths.
    pub files: Vec<String>,
}

/// Whether a file holds tests, going by its name: `tests.blood`, `test.blood`, and a name that ends in `_tests`, `_test` or `_spec`.
pub fn is_test(file: &str) -> bool {
    re!(r"(^|[/_])(tests?|_spec)\.blood$|_(tests|spec)\.blood$").is_match(file)
}

/// The text that `package.blood` gives for a field, such as its name.
pub fn field(manifest: &str, name: &str) -> Option<String> {
    let at_start = regex::Regex::new(&format!(r#"(?m)^\s*{name}:\s*"([^"]*)""#)).ok()?;
    let anywhere = regex::Regex::new(&format!(r#"\b{name}:\s*"([^"]*)""#)).ok()?;
    at_start.captures(manifest).or_else(|| anywhere.captures(manifest)).map(|found| found[1].to_string())
}

/// The Blood files under a folder. A folder or file whose name begins with a dot isn't looked at, so the packages that Blood
/// unpacks under `.blood` aren't. No link is followed, so that nothing outside the folder is read. (A registry's checker
/// reads a copy that has no links in it.)
fn blood_files(folder: &Path, from: &str, found: &mut Vec<String>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let (name, kind) = (entry.file_name().to_string_lossy().into_owned(), entry.file_type()?);
        if name.starts_with('.') {
            continue;
        }
        let path = if from.is_empty() { name.clone() } else { format!("{from}/{name}") };
        if kind.is_dir() {
            blood_files(&entry.path(), &path, found)?;
        } else if kind.is_file() && name.ends_with(".blood") {
            found.push(path);
        }
    }
    Ok(())
}

impl Package {
    /// The package in this folder.
    pub fn read(folder: &Path) -> Result<Package, Unavailable> {
        let said = |error: std::io::Error| Unavailable(format!("Box can't read {}: {error}.", folder.display()));
        let none = |_| Unavailable(format!("{} has no package.blood, so it is no Blood package.", folder.display()));
        let manifest = std::fs::read_to_string(folder.join("package.blood")).map_err(none)?;
        let unnamed = || Unavailable(format!("The package.blood in {} gives no name.", folder.display()));
        let name = field(&manifest, "name").filter(|name| !name.is_empty()).ok_or_else(unnamed)?;
        let mut files = vec![];
        blood_files(folder, "", &mut files).map_err(said)?;
        files.sort();
        Ok(Package { folder: folder.to_path_buf(), name, version: field(&manifest, "version").unwrap_or_default(), files })
    }

    /// The package that a file belongs to: the nearest folder above it with a `package.blood`. With it, the file's path from there.
    pub fn of(file: &Path) -> Result<(Package, String), Unavailable> {
        let lost = || Unavailable(format!("{} is in no folder with a package.blood, so it belongs to no Blood package.", file.display()));
        let mut folder = file.parent().ok_or_else(lost)?;
        while !folder.join("package.blood").is_file() {
            folder = folder.parent().ok_or_else(lost)?;
        }
        let inside = file.strip_prefix(folder).map_err(|_| lost())?;
        let name = inside.components().map(|part| part.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
        Ok((Package::read(folder)?, name))
    }

    /// What a report names as checked: the name and the version.
    pub fn unit(&self) -> String {
        if self.version.is_empty() { self.name.clone() } else { format!("{} {}", self.name, self.version) }
    }

    /// Its own files that are no tests. Blood's answers about a package are read for these.
    pub fn own(&self) -> impl Iterator<Item = &String> {
        self.files.iter().filter(|file| !is_test(file))
    }

    /// The one of the package's own files that are no tests which Blood means by a path, if it means one. Blood writes a path
    /// from the package's folder. It could write `./a.blood` for `a.blood`, or the full path.
    pub fn has(&self, file: &str) -> Option<&String> {
        let inside = match file.starts_with('/') {
            true => Path::new(file).strip_prefix(std::path::absolute(&self.folder).ok()?).ok()?.to_string_lossy().into_owned(),
            false => file.to_string(),
        };
        let mut parts: Vec<&str> = vec![];
        for part in inside.split('/').filter(|part| !part.is_empty() && *part != ".") {
            if part == ".." {
                // A path that leaves the folder names nothing in it.
                parts.pop()?;
            } else {
                parts.push(part);
            }
        }
        let plain = parts.join("/");
        self.own().find(|own| **own == plain)
    }

    pub fn text(&self, file: &str) -> Result<String, Unavailable> {
        std::fs::read_to_string(self.folder.join(file)).map_err(|error| Unavailable(format!("Box can't read {file}: {error}.")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_test_file_is_known_by_its_name() {
        for file in ["tests.blood", "test.blood", "pages_tests.blood", "a/tests.blood", "cart_spec.blood", "a/_spec.blood", "x_test.blood"] {
            assert!(is_test(file), "{file}");
        }
        for file in ["pages.blood", "contests.blood", "latest.blood", "spec.blood", "tests/pages.blood", "tests.blood.txt"] {
            assert!(!is_test(file), "{file}");
        }
    }

    #[test]
    fn a_file_is_found_however_blood_writes_its_path() {
        let files = ["a.blood", "b/c.blood", "b/c_tests.blood"].map(str::to_string).to_vec();
        let package = Package { folder: PathBuf::from("/somewhere/pack"), name: "pack".to_string(), version: String::new(), files };
        for (written, meant) in [
            ("a.blood", "a.blood"),
            ("./a.blood", "a.blood"),
            ("b//c.blood", "b/c.blood"),
            ("b/../a.blood", "a.blood"),
            ("/somewhere/pack/b/c.blood", "b/c.blood"),
        ] {
            assert_eq!(package.has(written).map(String::as_str), Some(meant), "{written}");
        }
        // A test, a file of another package, and a path that leaves the folder are none of its own.
        for written in ["b/c_tests.blood", "std/map.blood", "../pack/a.blood", "/elsewhere/a.blood", ".blood/dep/a.blood", ""] {
            assert_eq!(package.has(written), None, "{written}");
        }
        assert_eq!(package.unit(), "pack");
    }

    #[test]
    fn a_field_is_read_from_the_package_file() {
        let manifest = "/// What it is.\nPackage {\n    name: \"pages\"\n    version: \"0.1.0\"\n    caps: []\n}\n";
        assert_eq!(field(manifest, "name").as_deref(), Some("pages"));
        assert_eq!(field(manifest, "version").as_deref(), Some("0.1.0"));
        assert_eq!(field(manifest, "license"), None);
        // The one at the start of a line counts before one inside another thing.
        assert_eq!(field("Package { windows: Windows { name: \"w\" }\n  name: \"p\" }", "name").as_deref(), Some("p"));
        assert_eq!(field("Package { name: \"p\" }", "name").as_deref(), Some("p"));
    }
}
