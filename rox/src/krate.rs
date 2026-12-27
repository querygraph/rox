//! Find the files that a crate is made of.

use crate::conditions::{settled, unwrapped};
use crate::cow::with_clone;
use crate::expand::{laid_out, opened};
use crate::needing;
use crate::pinned::written_out;
use crate::report::Used;
use crate::scripts::{self, included};
use crate::source::{Text, Token, before, blank, closing, first_word, get, is_import, put, says, string, text, tokens};
use crate::without::parts;
use crate::written::{hands_on, wrappers};
use crate::{Unavailable, at, cargo};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// The text of files that an editor shows, by full path.
pub type Visible = HashMap<String, String>;

#[derive(Clone, Debug, Default)]
pub struct Crate {
    /// The one that holds the root.
    pub folder: PathBuf,
    pub root: String,
    /// The folder of its package, which has a Cargo.toml if there is one. Other programs name its files from there.
    pub home: PathBuf,
    /// What other programs call it: its name and its version, if Rox knows both.
    pub unit: String,
    /// Each file's path below the folder, and its text.
    pub files: Vec<(String, Text)>,
    /// Those of them where we put in what a file includes or a macro writes, as they are saved.
    pub saved: Vec<(String, Text)>,
    /// Where the marked copy of a file goes, if `#[path]` gave its module a file of another name. Rattle looks there.
    pub places: Vec<(String, String)>,
    pub edition: String,
    /// Also each `cfg` that its build script set, with `scripts::SET` before it.
    pub features: Vec<String>,
    /// With its version, if it is a dependency.
    pub name: String,
    /// Which one it is and where it comes from, if it is a dependency.
    pub package: Option<Used>,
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
    /// Where that wrote its files, if it ran.
    pub out: Option<PathBuf>,
    /// The files of those that the crate includes, by their path in that folder.
    pub generated: Vec<(String, Text)>,
    /// See `wrappers`, which fills it.
    pub wraps: OnceLock<BTreeSet<String>>,
    pub hands: OnceLock<BTreeMap<String, bool>>,
    /// Its files as `gives` reads them.
    pub open: OnceLock<Vec<Text>>,
}

impl Crate {
    /// A file of this crate as other programs name it: from the folder of its package, as in `src/lib.rs`.
    pub fn from_home(&self, name: &str) -> String {
        if self.home.as_os_str().is_empty() { name.to_string() } else { relative(&clean(&self.folder.join(name)), &self.home) }
    }

    /// What the files of this crate and of those that it uses give their types.
    pub fn gives(&self) -> needing::Given {
        let below = self.closure();
        let text = |(_, text): &'_ (String, Text)| -> Text { text.clone() };
        let own: Vec<Text> = self.files.iter().map(text).collect();
        needing::Given::new(own.iter().map(|text| text.as_slice()), below.iter().flat_map(|each| each.open()).map(|text| text.as_slice()))
    }

    /// Its files without what their `cfg`s leave out, and without the macros around items that they only hand on.
    fn open(&self) -> &[Text] {
        self.open.get_or_init(|| self.files.iter().map(|(_, text)| unwrapped(&settled(text, &self.features, self.wrappers()), self.hands_on())).collect())
    }

    /// See `through.rs`. A crate that uses another can have values of other types, so this is about all of them.
    pub fn unlike(&self) -> std::collections::BTreeSet<String> {
        let below = self.closure();
        let read: Vec<_> = below.iter().flat_map(|each| each.open()).chain(self.open()).map(|text| tokens(text)).collect();
        crate::through::unlike(&read.iter().map(Vec::as_slice).collect::<Vec<_>>())
    }

    /// See `needing::needing`.
    pub fn needing(&self, gone: &mut needing::Gone, given: &needing::Given) -> needing::Needed {
        let read: Vec<_> = self.files.iter().map(|(_, text)| tokens(text)).collect();
        let (start, before) = (std::time::Instant::now(), gone.len());
        let found = needing::needing(&read.iter().map(Vec::as_slice).collect::<Vec<_>>(), gone, given);
        if std::env::var_os("ROX_TRACE").is_some() {
            eprintln!(
                "needing {} files={} words={} gone {}->{} found={} {:.1}s",
                self.name,
                read.len(),
                read.iter().map(Vec::len).sum::<usize>(),
                before,
                gone.len(),
                found.len(),
                start.elapsed().as_secs_f64()
            );
        }
        found
    }

    /// The same crate with calls of this macro replaced by what they write, if any can be.
    pub fn laid_out(&self, name: &str) -> Option<Arc<Crate>> {
        // An attribute would be about only the first item, so those that a `cfg` settles go first.
        let has_call = |text: &Text| tokens(text).windows(2).any(|w| w[0].is(name) && w[1].is("!"));
        let on = |(file, text): &(String, Text)| (file.clone(), if has_call(text) { settled(text, &self.features, self.wrappers()) } else { text.clone() });
        let files = laid_out(&self.files.iter().map(on).collect::<Vec<_>>(), name)?;
        let changed = files.iter().zip(&self.files).filter(|((name, now), (_, was))| now != was && get(&self.saved, name).is_none());
        let saved = self.saved.iter().cloned().chain(changed.map(|(_, was)| was.clone())).collect();
        Some(Arc::new(Crate { files, saved, wraps: OnceLock::new(), hands: OnceLock::new(), open: OnceLock::new(), ..self.clone() }))
    }

    /// The same crate with other text.
    pub fn with_files(&self, files: &[(String, Text)]) -> Arc<Crate> {
        let as_saved = |(name, saved): &(String, Text)| {
            let (made, shown) = (get(files, name)?, get(&self.files, name)?);
            Some((name.clone(), as_saved(made, shown, saved)))
        };
        let saved = self.saved.iter().filter_map(as_saved).collect();
        Arc::new(Crate { files: files.to_vec(), saved, wraps: OnceLock::new(), hands: OnceLock::new(), open: OnceLock::new(), ..self.clone() })
    }

    /// Its macros that only take whole items and hand them on. A `cfg` that is given to one means what it does elsewhere.
    pub fn wrappers(&self) -> &BTreeSet<String> {
        self.wraps.get_or_init(|| {
            let read = self.files.iter().map(|(name, text)| (name.as_str(), tokens(text))).filter(|(_, items)| items.iter().any(|t| t.is("macro_rules")));
            wrappers(&read.collect::<Vec<_>>())
        })
    }

    /// Those of them that write exactly the items that they get, and those that write nothing, with these features.
    pub fn hands_on(&self) -> &BTreeMap<String, bool> {
        self.hands.get_or_init(|| {
            let wrap = self.wrappers();
            let defines = |items: &[Token]| (2..items.len()).any(|i| items[i - 2].is("macro_rules") && wrap.contains(&items[i].text));
            let read = self.files.iter().filter(|(_, text)| !wrap.is_empty() && defines(&tokens(text)));
            let mut found = hands_on(&read.map(|(_, text)| tokens(&settled(text, &self.features, wrap))).collect::<Vec<_>>(), wrap);
            // A file can also bring in another crate's macro of that name.
            for items in self.files.iter().filter(|_| !found.is_empty()).map(|(_, text)| tokens(text)).collect::<Vec<_>>() {
                for at in (0..items.len()).filter(|&i| is_import(&items, i)) {
                    let end = (at..items.len()).find(|&i| items[i].is(";")).unwrap_or(items.len());
                    for part in parts(&items, at + 1, end) {
                        if part.path.len() > 1 && !part.path[0].is_in(&["crate", "self", "super"]) {
                            found.remove(part.name);
                        }
                    }
                }
            }
            found
        })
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

    /// The crates of `closure`, each after those that it uses.
    pub fn below_first(&self) -> Vec<Arc<Crate>> {
        fn add(each: &Arc<Crate>, seen: &mut BTreeSet<String>, found: &mut Vec<Arc<Crate>>) {
            if seen.insert(each.name.clone()) {
                each.uses.iter().for_each(|(_, used)| add(used, seen, found));
                found.push(each.clone());
            }
        }
        let (mut seen, mut found) = (BTreeSet::new(), vec![]);
        self.uses.iter().for_each(|(_, used)| add(used, &mut seen, &mut found));
        found
    }

    /// What a report says of each crate in `closure`. Two that differ only in where they come from are both there.
    pub fn packages(&self) -> BTreeSet<Used> {
        let (mut seen, mut waiting): (Vec<&Arc<Crate>>, Vec<_>) = (vec![], self.uses.iter().map(|(_, c)| c).collect());
        while let Some(each) = waiting.pop() {
            if !seen.iter().any(|c| Arc::ptr_eq(c, each)) {
                waiting.extend(each.uses.iter().map(|(_, c)| c));
                seen.push(each);
            }
        }
        seen.into_iter().filter_map(|c| c.package.clone()).collect()
    }

    /// What is beside this project, without the files of one crate that it uses.
    pub fn beside_only(&self, of: &Crate) -> impl Iterator<Item = &(String, Text)> {
        let own: BTreeSet<PathBuf> = of.texts().map(|(name, _)| resolve(&of.folder.join(name))).collect();
        self.beside.iter().filter(move |(name, _)| !own.contains(&resolve(&self.folder.join(name))))
    }

    /// Every text that decides what is checked.
    pub fn texts(&self) -> impl Iterator<Item = &(String, Text)> {
        self.own_texts().chain(&self.beside)
    }

    /// Its own files, as they are saved.
    pub fn own_texts(&self) -> impl Iterator<Item = &(String, Text)> {
        self.files.iter().map(|file| self.saved.iter().find(|(name, _)| *name == file.0).unwrap_or(file))
    }
}

/// A file that we changed after we put more in it, without that. Each line that is still what it was then is as it was before.
fn as_saved(made: &[char], shown: &[char], saved: &[char]) -> Text {
    // What we put in is on one line, and stands for all lines that it took the place of.
    let (mut lines, mut is_ours) = (shown.split(|&c| c == '\n').zip(saved.split(|&c| c == '\n')), false);
    let line = |one: &[char]| {
        let Some((shown, saved)) = lines.next() else { return one.to_vec() };
        is_ours = shown != saved && (is_ours || shown != one);
        if shown == one && !is_ours { saved.to_vec() } else { one.to_vec() }
    };
    made.split(|&c| c == '\n').map(line).collect::<Vec<_>>().join(&'\n')
}

/// The one that a person means by `NAME`, `NAME@VERSION` or `NAME VERSION`.
pub fn named<'a, T>(all: &'a [T], name: &str, full: impl Fn(&T) -> &str) -> Result<&'a T, Unavailable> {
    let is_meant = |full: &str| full == name || full.replacen(' ', "@", 1) == name || full.split(' ').next() == Some(name);
    match all.iter().filter(|each| is_meant(full(each))).collect::<Vec<_>>().as_slice() {
        [] => Err(Unavailable(format!("This project doesn't use a crate `{name}`."))),
        [one] => Ok(one),
        many => Err(Unavailable(format!("Say which one: {}.", many.iter().map(|each| full(each).replacen(' ', "@", 1)).collect::<Vec<_>>().join(", ")))),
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
    find_with(path, visible, false)
}

/// The same, and `scripts` says to run the build scripts first.
pub fn find_with(path: &Path, visible: &Visible, scripts: bool) -> Result<Crate, Unavailable> {
    find_as(path, visible, scripts, true)
}

/// The same for a list of one file's functions, which is about the crate's own text. A crate from elsewhere is named and
/// not read, so the list doesn't wait for it. The crate's own files and what is beside it are the same, so the list names
/// the files that a check with the same `scripts` reads.
pub fn find_own(path: &Path, visible: &Visible, scripts: bool) -> Result<Crate, Unavailable> {
    find_as(path, visible, scripts, false)
}

/// Whether the texts that were handed over are of this crate's files and of what is beside it, each one and no other. An editor
/// shows a verdict only while the files that it listed stay as they are, so an answer about other files is of no use to it.
pub fn lists(visible: &Visible, of: &Crate) -> bool {
    let listed: BTreeSet<String> = visible.keys().map(|full| relative(Path::new(full), &of.folder)).collect();
    let has: BTreeSet<&String> = of.texts().map(|(name, _)| name).collect();
    listed.len() == has.len() && has.iter().all(|name| listed.contains(*name))
}

/// `far` says to read the crates from elsewhere too.
fn find_as(path: &Path, visible: &Visible, scripts: bool, far: bool) -> Result<Crate, Unavailable> {
    let mut path = resolve(path);
    if path.ends_with("Cargo.toml") {
        path.pop();
    }
    let root_in = |package: &Path| ["lib.rs", "main.rs"].map(|name| package.join("src").join(name)).into_iter().filter(|p| p.exists());
    if path.is_dir() {
        let Some(root) = root_in(&path).next() else { return Err(Unavailable(format!("{} has no src/lib.rs or src/main.rs.", path.display()))) };
        return read(&root, Some(&path), visible, scripts, far);
    }
    let package = path.ancestors().skip(1).find(|p| p.join("Cargo.toml").exists());
    if let Some(package) = package
        && path.strip_prefix(package.join("src")).is_ok_and(|inside| !inside.starts_with("bin"))
    {
        for root in root_in(package) {
            let found = read(&root, Some(package), visible, scripts, far)?;
            if get(&found.files, &relative(&path, &found.folder)).is_some() {
                return Ok(found);
            }
        }
    }
    read(&path, package, visible, scripts, far)
}

fn read(root: &Path, package: Option<&Path>, visible: &Visible, scripts: bool, far: bool) -> Result<Crate, Unavailable> {
    let mut made = Crate { edition: "2024".to_string(), ..placed(root) };
    made.home = package.map_or_else(|| made.folder.clone(), Path::to_path_buf);
    if let Some(package) = package {
        let path = package.join("Cargo.toml");
        let mut manifest = toml::Table::new();
        if path.exists() {
            let text = beside(&mut made, &path, visible)?;
            manifest = text.parse().map_err(|error| Unavailable(format!("{}: {error}", path.display())))?;
        }
        let about = manifest.get("package");
        let word = |key: &str| about.and_then(|p| p.get(key)).and_then(|said| said.as_str());
        if let (Some(name), Some(version)) = (word("name"), word("version")) {
            made.unit = cargo::called(name, version, package);
        }
        made.script = match about.and_then(|p| p.get("build")) {
            Some(given) => given.as_bool() != Some(false),
            None => package.join("build.rs").exists(),
        };
        made.edition = about.and_then(|p| p.get("edition")).map_or("2015", |e| e.as_str().unwrap_or("2024")).to_string();
        made.features = defaults(&manifest);
        let ours = made.script && scripts;
        if ours || cargo::uses_others(&manifest, &made.features) {
            let said = if scripts { scripts::run(&path)? } else { BTreeMap::new() };
            let (found, workspace) = cargo::packages(&path, &said)?;
            let top = &found[0];
            made.unit = top.name.clone();
            made.out = top.said.as_ref().map(|said| said.out.clone());
            (made.edition, made.features) = (top.edition.clone(), top.features.clone());
            for name in ["Cargo.toml", "Cargo.lock"] {
                if workspace.join(name).exists() {
                    beside(&mut made, &workspace.join(name), visible)?;
                }
            }
            let (mut others, read) = (vec![], read_all(&found, visible, far));
            for (name, each) in &top.uses {
                made.uses.push((name.clone(), used(*each, &found, &read, &mut others, far)?));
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
pub fn without_off_modules(text: &[char], features: &[String], wrappers: &BTreeSet<String>) -> Text {
    let (items, mut made) = (tokens(text), text.to_vec());
    let on = settled(text, features, wrappers);
    for i in (0..items.len()).filter(|&i| items[i].is("mod") && says(&items, i + 2, &[";"]) && on[items[i].start] != text[items[i].start]) {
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

/// The files of each crate that the first one reaches, read at once on several threads, since no crate's files depend on another's.
/// Without `far`, only those of the crates in the project's own folders.
fn read_all(all: &[cargo::Found], visible: &Visible, far: bool) -> Vec<Read> {
    let mut reached = vec![false; all.len()];
    let mut next: Vec<usize> = all.first().map(|top| top.uses.iter().map(|(_, i)| *i).collect()).unwrap_or_default();
    while let Some(i) = next.pop() {
        if !std::mem::replace(&mut reached[i], true) {
            next.extend(all[i].uses.iter().map(|(_, i)| *i));
        }
    }
    let read: Vec<Read> = all.iter().map(|_| std::sync::Mutex::new(None)).collect();
    let at = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get()).min(all.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..threads {
            scope.spawn(|| {
                loop {
                    let i = at.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    if i >= all.len() {
                        break;
                    }
                    if reached[i] && (far || all[i].near) {
                        *read[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(read_one(&all[i], visible));
                    }
                }
            });
        }
    });
    read
}

type Read = std::sync::Mutex<Option<Result<Crate, Unavailable>>>;

/// What Cargo says of a crate, without any of its files.
fn bare(found: &cargo::Found) -> Crate {
    let (name, home, folder) = (found.name.clone(), found.folder.clone(), found.folder.clone());
    Crate { folder, unit: name.clone(), name, home, package: Some(found.package.clone()), unread: found.unread.clone(), ..Crate::default() }
}

/// A crate that Cargo found, without the crates that it uses.
fn read_one(found: &cargo::Found, visible: &Visible) -> Result<Crate, Unavailable> {
    let about = bare(found);
    let Some(root) = &found.root else {
        return Ok(about); // such as a procedural macro, which has no items that we could name
    };
    let mut one = Crate {
        edition: found.edition.clone(),
        features: found.features.clone(),
        script: found.script,
        out: found.said.as_ref().map(|said| said.out.clone()),
        library: found.library.clone().unwrap_or_default(),
        name: about.name,
        package: about.package,
        unread: about.unread,
        home: about.home,
        unit: about.unit,
        ..placed(root)
    };
    if found.near {
        let manifest = found.folder.join("Cargo.toml");
        let place = relative(&manifest, &one.folder);
        put(&mut one.beside, &place, text(&read_text(&manifest)?));
    }
    add_files(&mut one, root, visible)?;
    Ok(one)
}

/// The crate that Cargo found at `i`. One that several others use is made once. Without `far`, one from elsewhere wasn't read
/// and has no files. What it uses is still followed, as Cargo says it, so the same crates of the project are found through it.
fn used(i: usize, all: &[cargo::Found], read: &[Read], made: &mut Vec<(usize, Arc<Crate>)>, far: bool) -> Result<Arc<Crate>, Unavailable> {
    if let Some((_, there)) = made.iter().find(|(j, _)| *j == i) {
        return Ok(there.clone());
    }
    let mut made_one = match read[i].lock().unwrap_or_else(|e| e.into_inner()).take() {
        Some(read) => read?,
        None if !far && !all[i].near => bare(&all[i]),
        None => unreachable!("each crate that is reached was read"),
    };
    if all[i].root.is_some() {
        for (name, each) in &all[i].uses {
            made_one.uses.push((name.clone(), used(*each, all, read, made, far)?));
        }
    }
    let one = Arc::new(made_one);
    made.push((i, one.clone()));
    Ok(one)
}

fn add_files(made: &mut Crate, root: &Path, visible: &Visible) -> Result<(), Unavailable> {
    fn add(made: &mut Crate, path: &Path, children: &Path, names: &str, visible: &Visible, macros: &mut Crate) -> Result<(), Unavailable> {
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
        let (saved, (found, others)) = (found.clone(), included(&found, path, made.out.as_deref()));
        for other in &others {
            match made.out.as_ref().and_then(|out| other.strip_prefix(out).ok()) {
                Some(place) => put(&mut made.generated, &place.to_string_lossy(), text(&read_text(other)?)),
                None => {
                    beside(made, &resolve(other), visible)?;
                }
            }
        }
        let (at, mut seen, mut read) = (made.files.len(), usize::MAX, BTreeSet::new());
        if let Some(found) = definitions(&found) {
            macros.files.push((name.clone(), found));
            (macros.wraps, macros.hands, macros.open) = (OnceLock::new(), OnceLock::new(), OnceLock::new());
        }
        made.files.push((name.clone(), found));
        let mut inside = vec![];
        loop {
            // A macro comes before its use, but it can be in a module that we have only just read. Then we look at this file again.
            if seen != macros.files.len() {
                seen = macros.files.len();
                made.files[at].1 = {
                    let on = |(name, text): &(String, Text)| (name.clone(), settled(text, &made.features, macros.wrappers()));
                    with_clone(&written_out(&opened(&made.files[at].1, &macros.files.iter().map(on).collect::<Vec<_>>())))
                };
                // A module whose `cfg` is off has a file that isn't built, such as one for Windows.
                inside = modules(&unwrapped(&settled(&made.files[at].1, &made.features, macros.wrappers()), macros.hands_on()));
            }
            let is_new = |m: &&Module| !read.contains(&(m.within.clone(), m.name.clone()));
            let Some(Module { within, name: module, given, written }) = inside.iter().find(is_new).cloned() else {
                if made.files[at].1 != saved {
                    made.saved.push((name, saved));
                }
                return Ok(());
            };
            read.insert((within.clone(), module.clone()));
            let children = &if within.is_empty() { children.to_path_buf() } else { children.join(&within) };
            let folder = children.join(&module);
            let names = format!("{names}{within}{module}");
            if let Some((given, _)) = given {
                let child = clean(&if within.is_empty() { path.with_file_name(given) } else { children.join(given) });
                if child.exists() {
                    put_at(made, &child, &names);
                    add(made, &child, child.parent().unwrap_or(children), &(names + "/"), visible, macros)?;
                } else if !written {
                    absent(made, &module);
                }
            } else if let Some(child) = [children.join(format!("{module}.rs")), folder.join("mod.rs")].into_iter().find(|p| p.exists()) {
                put_at(made, &child, &names);
                add(made, &child, &folder, &(names + "/"), visible, macros)?;
            } else if !written {
                absent(made, &module);
            }
        }
    }
    let folder = made.folder.clone();
    add(made, root, &folder, "", visible, &mut Crate { features: made.features.clone(), ..Crate::default() })
}

/// A module without a file. `rustix` has `#[cfg_attr(linux_raw, path = "..")] mod backend;`, and only its build script sets `linux_raw`.
/// Rattle would look for the file and fail, so the crate counts as one that it can't read.
fn absent(made: &mut Crate, module: &str) {
    if made.unread.is_empty() {
        let by_script = if made.script && made.out.is_none() { ", and its build script, which Rox didn't run, may say where it is" } else { "" };
        made.unread = format!("the file of its module `{module}` isn't there{by_script}");
    }
}

/// Only the macros that a file defines, with the attributes of each.
fn definitions(whole: &[char]) -> Option<Text> {
    let items = tokens(whole);
    let of = (0..items.len()).filter(|&i| items[i].is("macro_rules") && says(&items, i + 1, &["!"]) && i + 3 < items.len());
    let found: Text = of.flat_map(|i| [&whole[before(&items, i)..items[closing(&items, i + 3)].end], &['\n']]).flatten().copied().collect();
    Some(found).filter(|found| !found.is_empty())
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
#[derive(Clone)]
struct Module {
    /// The modules in the same file whose braces it is in, as `a/b/`.
    within: String,
    name: String,
    /// The file that `#[path]` gives, with the place of that among the words.
    given: Option<(String, usize)>,
    /// Whether a `macro_rules` writes it. Then its file is beside the file that calls the macro, which can be another.
    written: bool,
}

fn modules(text: &[char]) -> Vec<Module> {
    let items = tokens(text);
    let (mut found, mut given, mut written) = (vec![], None, 0);
    // For each open brace, the name of the module that it is of.
    let mut open: Vec<Option<&str>> = vec![];
    for i in 0..items.len() {
        if items[i].is("macro_rules") && says(&items, i + 1, &["!"]) && i + 3 < items.len() {
            written = written.max(closing(&items, i + 3));
        }
        if items[i].is("{") {
            open.push((i > 1 && items[i - 2].is("mod")).then(|| items[i - 1].text.trim_start_matches("r#")));
        } else if items[i].is("}") {
            open.pop();
        }
        if says(&items, i, &["#", "[", "path", "="]) && says(&items, i + 5, &["]"]) {
            given = Some((items[i + 4].text.trim_matches('"').to_string(), i));
        } else if items[i].is("mod") && says(&items, i + 2, &[";"]) {
            let within = open.iter().flatten().map(|name| format!("{name}/")).collect();
            found.push(Module { within, name: items[i + 1].text.trim_start_matches("r#").to_string(), given: given.take(), written: i < written });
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
