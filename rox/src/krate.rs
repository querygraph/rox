//! Find the files that a crate is made of.

use crate::source::{Text, before, blank, first_word, get, put, says, string, text, tokens};
use crate::written::wrappers;
use crate::{Unavailable, at, cargo, conditions};
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The text of files that an editor shows, by full path.
pub type Visible = HashMap<String, String>;

#[derive(Clone, Debug, Default)]
pub struct Crate {
    /// The one that holds the root.
    pub folder: PathBuf,
    pub root: String,
    /// Each file's path below the folder, and its text.
    pub files: Vec<(String, Text)>,
    /// Where the marked copy of a file goes, if `#[path]` gave its module a file of another name. Rattle looks there.
    pub places: Vec<(String, String)>,
    pub edition: String,
    pub features: Vec<String>,
    /// With its version, if it is a dependency.
    pub name: String,
    /// The name that code uses for it, if it is a dependency.
    pub library: String,
    /// The other crates that it uses, by the name that it has for each.
    pub uses: Vec<(String, Arc<Crate>)>,
    /// Other text in the project that decides what is checked, by its path from the folder.
    pub beside: Vec<(String, Text)>,
    /// Why Rox doesn't try to check it.
    pub unread: String,
    /// Whether Cargo would run a build script for it.
    pub script: bool,
    /// See `wrappers`, which fills it.
    pub wraps: OnceLock<BTreeSet<String>>,
}

impl Crate {
    /// The same crate with other text.
    pub fn with_files(&self, files: &[(String, Text)]) -> Arc<Crate> {
        Arc::new(Crate { files: files.to_vec(), wraps: OnceLock::new(), ..self.clone() })
    }

    /// Its macros that only take whole items and hand them on. A `cfg` that is given to one means what it does elsewhere.
    pub fn wrappers(&self) -> &BTreeSet<String> {
        self.wraps.get_or_init(|| wrappers(&self.files.iter().map(|(name, text)| (name.as_str(), tokens(text))).collect::<Vec<_>>()))
    }

    /// Where a file goes in a marked copy. There, Rattle looks for `a.rt` and not for `a/mod.rt`.
    pub fn marked_name(&self, name: &str) -> String {
        if name == self.root {
            return "lib.rt".to_string();
        }
        match (self.places.iter().find(|(file, _)| file == name), name.strip_suffix(".rs")) {
            (Some((_, place)), _) => place.clone(),
            (None, Some(stem)) => format!("{}.rt", stem.strip_suffix("/mod").unwrap_or(stem)),
            _ => name.to_string(),
        }
    }

    /// All the crates that it uses, itself or through others.
    pub fn closure(&self) -> Vec<Arc<Crate>> {
        let (mut found, mut waiting): (Vec<Arc<Crate>>, Vec<_>) = (vec![], self.uses.iter().map(|(_, c)| c.clone()).collect());
        while let Some(each) = waiting.pop() {
            if !found.iter().any(|c| c.name == each.name) {
                waiting.extend(each.uses.iter().map(|(_, c)| c.clone()));
                found.push(each);
            }
        }
        found
    }

    /// Every text that decides what is checked.
    pub fn texts(&self) -> impl Iterator<Item = &(String, Text)> {
        self.files.iter().chain(&self.beside)
    }
}

/// A full path without links. What isn't there keeps the name that it was given.
pub fn resolve(path: &Path) -> PathBuf {
    let mut full = std::env::current_dir().unwrap_or_default();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                full = full.canonicalize().unwrap_or(full);
                full.pop();
            }
            Component::CurDir => {}
            part => full.push(part),
        }
    }
    let there = full.ancestors().find_map(|p| p.canonicalize().ok().map(|real| (p.to_path_buf(), real)));
    match there {
        Some((given, real)) => full.strip_prefix(&given).map_or(full.clone(), |rest| if rest.as_os_str().is_empty() { real } else { real.join(rest) }),
        None => full,
    }
}

/// A path as it is said from a folder, with `/` between its parts.
pub fn relative(path: &Path, folder: &Path) -> String {
    let (path, folder): (Vec<_>, Vec<_>) = (path.components().collect(), folder.components().collect());
    let same = path.iter().zip(&folder).take_while(|(a, b)| a == b).count();
    let up = folder[same..].iter().map(|_| "..".to_string());
    let parts: Vec<String> = up.chain(path[same..].iter().map(|c| c.as_os_str().to_string_lossy().into_owned())).collect();
    if parts.is_empty() { ".".to_string() } else { parts.join("/") }
}

fn read_text(path: &Path) -> Result<String, Unavailable> {
    std::fs::read_to_string(path).map_err(at(path))
}

/// The crate of a file, a folder or a Cargo.toml.
pub fn find(path: &Path, visible: &Visible) -> Result<Crate, Unavailable> {
    let mut path = resolve(path);
    if path.ends_with("Cargo.toml") {
        path.pop();
    }
    let root_in = |package: &Path| ["lib.rs", "main.rs"].map(|name| package.join("src").join(name)).into_iter().filter(|p| p.exists());
    if path.is_dir() {
        let Some(root) = root_in(&path).next() else { return Err(Unavailable(format!("{} has no src/lib.rs or src/main.rs.", path.display()))) };
        return read(&root, Some(&path), visible);
    }
    let package = path.ancestors().skip(1).find(|p| p.join("Cargo.toml").exists());
    if let Some(package) = package
        && path.strip_prefix(package.join("src")).is_ok_and(|inside| !inside.starts_with("bin"))
    {
        for root in root_in(package) {
            let found = read(&root, Some(package), visible)?;
            if get(&found.files, &relative(&path, &found.folder)).is_some() {
                return Ok(found);
            }
        }
    }
    read(&path, package, visible)
}

fn read(root: &Path, package: Option<&Path>, visible: &Visible) -> Result<Crate, Unavailable> {
    let mut made = Crate { edition: "2024".to_string(), ..placed(root) };
    if let Some(package) = package {
        let path = package.join("Cargo.toml");
        let mut manifest = toml::Table::new();
        if path.exists() {
            let text = beside(&mut made, &path, visible)?;
            manifest = text.parse().map_err(|error| Unavailable(format!("{}: {error}", path.display())))?;
        }
        let about = manifest.get("package");
        made.script = match about.and_then(|p| p.get("build")) {
            Some(given) => given.as_bool() != Some(false),
            None => package.join("build.rs").exists(),
        };
        made.edition = about.and_then(|p| p.get("edition")).map_or("2015", |e| e.as_str().unwrap_or("2024")).to_string();
        made.features = defaults(&manifest);
        if cargo::uses_others(&manifest, &made.features) {
            let (found, workspace) = cargo::packages(&path)?;
            let top = &found[0];
            (made.edition, made.features) = (top.edition.clone(), top.features.clone());
            for name in ["Cargo.toml", "Cargo.lock"] {
                if workspace.join(name).exists() {
                    beside(&mut made, &workspace.join(name), visible)?;
                }
            }
            let mut others = vec![];
            for (name, each) in &top.uses {
                made.uses.push((name.clone(), used(*each, &found, visible, &mut others)?));
            }
            for (i, other) in &others {
                if found[*i].near {
                    for (path, text) in other.texts() {
                        put(&mut made.beside, &relative(&clean(&other.folder.join(path)), &made.folder), text.clone());
                    }
                }
            }
        }
    }
    add_files(&mut made, root, visible)?;
    Ok(made)
}

/// The text without each `#[path]` of a module in a file. In a marked copy, a file goes where Rattle looks without one.
pub fn without_paths(text: &[char]) -> Text {
    let mut made = text.to_vec();
    let items = tokens(text);
    for (_, at) in modules(text).into_iter().filter_map(|module| module.given) {
        blank(&mut made, items[at].start..items[at + 5].end);
    }
    made
}

/// The text without each `mod name;` that a `cfg` turns off. Nothing is built from its file, so the crate that we hand over doesn't have it, and
/// Rattle would look for it all the same.
pub fn without_off_modules(text: &[char], features: &[String]) -> Text {
    let (items, mut made) = (tokens(text), text.to_vec());
    let settled = conditions::settled(text, features, &BTreeSet::new());
    for i in (0..items.len()).filter(|&i| items[i].is("mod") && says(&items, i + 2, &[";"]) && settled[items[i].start] != text[items[i].start]) {
        blank(&mut made, before(&items, first_word(&items, i))..items[i + 2].end);
    }
    made
}

/// A path without `..`.
fn clean(path: &Path) -> PathBuf {
    let mut made = PathBuf::new();
    for part in path.components() {
        if part == Component::ParentDir {
            made.pop();
        } else {
            made.push(part);
        }
    }
    made
}

fn placed(root: &Path) -> Crate {
    let name = root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Crate { folder: root.parent().unwrap_or(Path::new("/")).to_path_buf(), root: name, ..Crate::default() }
}

fn beside(made: &mut Crate, path: &Path, visible: &Visible) -> Result<String, Unavailable> {
    let found = read_text(path)?;
    if visible.get(&*path.to_string_lossy()).is_some_and(|shown| *shown != found) {
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        return Err(Unavailable(format!("Save {name} first, since Cargo reads the saved one.")));
    }
    let place = relative(path, &made.folder);
    put(&mut made.beside, &place, text(&found));
    Ok(found)
}

/// The crate that Cargo found at `i`. One that several others use is made once.
fn used(i: usize, all: &[cargo::Found], visible: &Visible, made: &mut Vec<(usize, Arc<Crate>)>) -> Result<Arc<Crate>, Unavailable> {
    if let Some((_, there)) = made.iter().find(|(j, _)| *j == i) {
        return Ok(there.clone());
    }
    let found = &all[i];
    let about = Crate { name: found.name.clone(), unread: found.unread.clone(), ..Crate::default() };
    let made_one = if let Some(root) = &found.root {
        let mut one = Crate {
            edition: found.edition.clone(),
            features: found.features.clone(),
            script: found.script,
            library: found.library.clone().unwrap_or_default(),
            name: about.name,
            unread: about.unread,
            ..placed(root)
        };
        if found.near {
            let manifest = found.folder.join("Cargo.toml");
            let place = relative(&manifest, &one.folder);
            put(&mut one.beside, &place, text(&read_text(&manifest)?));
        }
        add_files(&mut one, root, visible)?;
        for (name, each) in &found.uses {
            one.uses.push((name.clone(), used(*each, all, visible, made)?));
        }
        one
    } else {
        Crate { folder: found.folder.clone(), ..about } // such as a procedural macro, which has no items that we could name
    };
    let one = Arc::new(made_one);
    made.push((i, one.clone()));
    Ok(one)
}

fn add_files(made: &mut Crate, root: &Path, visible: &Visible) -> Result<(), Unavailable> {
    fn add(made: &mut Crate, path: &Path, children: &Path, names: &str, visible: &Visible) -> Result<(), Unavailable> {
        let name = relative(path, &made.folder);
        if get(&made.files, &name).is_some() {
            return Ok(());
        }
        // Rattle gets the crate in a folder of its own, where no other file ends in `.rs`.
        if name.starts_with("../../") || !name.ends_with(".rs") {
            return Err(Unavailable(format!("{} is a module of this crate, and Rox can't hand it to Rattle from there.", path.display())));
        }
        let found = match visible.get(&*path.to_string_lossy()) {
            Some(shown) => text(shown),
            None => text(&read_text(path)?),
        };
        // A module whose `cfg` is off has a file that isn't built, such as one for Windows.
        let inside = modules(&conditions::settled(&found, &made.features, &BTreeSet::new()));
        made.files.push((name, found));
        for Module { within, name: module, given } in inside {
            let children = &if within.is_empty() { children.to_path_buf() } else { children.join(&within) };
            let folder = children.join(&module);
            let names = format!("{names}{within}{module}");
            if let Some((given, _)) = given {
                let child = clean(&if within.is_empty() { path.with_file_name(given) } else { children.join(given) });
                if child.exists() {
                    put_at(made, &child, &names);
                    add(made, &child, child.parent().unwrap_or(children), &(names + "/"), visible)?;
                }
            } else if let Some(child) = [children.join(format!("{module}.rs")), folder.join("mod.rs")].into_iter().find(|p| p.exists()) {
                put_at(made, &child, &names);
                add(made, &child, &folder, &(names + "/"), visible)?;
            }
        }
        Ok(())
    }
    let folder = made.folder.clone();
    add(made, root, &folder, "", visible)
}

/// Note where the marked copy of a module's file goes, if the file's own name doesn't say.
fn put_at(made: &mut Crate, file: &Path, names: &str) {
    let (name, place) = (relative(file, &made.folder), format!("{names}.rt"));
    if made.marked_name(&name) != place && get(&made.files, &name).is_none() {
        made.places.push((name, place));
    }
}

fn defaults(manifest: &toml::Table) -> Vec<String> {
    let Some(features) = manifest.get("features").and_then(|f| f.as_table()) else { return vec![] };
    let (mut chosen, mut waiting) = (vec![], vec!["default".to_string()]);
    while let Some(name) = waiting.pop() {
        if let Some(more) = features.get(&name).filter(|_| !chosen.contains(&name)) {
            waiting.extend(more.as_array().into_iter().flatten().filter_map(|m| m.as_str().map(str::to_string)));
            chosen.push(name);
        }
    }
    chosen.sort();
    chosen
}

/// A `mod name;`.
struct Module {
    /// The modules in the same file whose braces it is in, as `a/b/`.
    within: String,
    name: String,
    /// The file that `#[path]` gives, with the place of that among the words.
    given: Option<(String, usize)>,
}

fn modules(text: &[char]) -> Vec<Module> {
    let items = tokens(text);
    let (mut found, mut given) = (vec![], None);
    // For each open brace, the name of the module that it is of.
    let mut open: Vec<Option<&str>> = vec![];
    for i in 0..items.len() {
        if items[i].is("{") {
            open.push((i > 1 && items[i - 2].is("mod")).then(|| items[i - 1].text.trim_start_matches("r#")));
        } else if items[i].is("}") {
            open.pop();
        }
        if says(&items, i, &["#", "[", "path", "="]) && says(&items, i + 5, &["]"]) {
            given = Some((items[i + 4].text.trim_matches('"').to_string(), i));
        } else if items[i].is("mod") && says(&items, i + 2, &[";"]) {
            let within = open.iter().flatten().map(|name| format!("{name}/")).collect();
            found.push(Module { within, name: items[i + 1].text.trim_start_matches("r#").to_string(), given: given.take() });
        } else if items[i].is_in(&[";", "{", "}"]) {
            given = None;
        }
    }
    found
}

/// A crate's files as an editor would have them, for a test.
pub fn as_visible(made: &Crate) -> Visible {
    made.files.iter().map(|(name, text)| (made.folder.join(name).to_string_lossy().into_owned(), string(text))).collect()
}
