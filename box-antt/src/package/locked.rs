//! A locked package can be checked alongside its dependencies. Keep the
//! compiler's complete set of package names and the digest of the lock
//! bound to the proof, but accept definitions only from the selected root.
use super::{Files, sha};
use anyhow::{Context, Result, bail, ensure};
use serde_json::Value;
use std::{collections::BTreeSet, fs, io, path::Path};

pub(super) fn read(root: &Path) -> Result<Option<String>> {
    let path = root.join("package.lock");
    match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        meta => ensure!(meta?.is_file(), "package.lock must be a regular file"),
    }
    Ok(Some(fs::read_to_string(path)?))
}

// The compiler has parsed the manifest. Locate the direct name field,
// skipping nested dependency names and comments regardless of field order.
fn name<'a>(fields: &[&'a str]) -> Result<&'a str> {
    let mut depth = 0usize;
    let mut found = None;
    for (i, token) in fields.iter().enumerate() {
        match *token {
            "{" | "[" | "(" => depth += 1,
            "}" if depth == 0 => return found.context("missing package name"),
            "}" | "]" | ")" => depth = depth.checked_sub(1).context("unexpected closing bracket")?,
            "name" if depth == 0 => {
                let [":", value, ..] = &fields[i + 1..] else { bail!("unexpected package name field") };
                let value = value.strip_prefix('"').and_then(|s| s.strip_suffix('"')).context("expected a quoted package name")?;
                ensure!(!value.is_empty() && found.replace(value).is_none(), "empty or duplicate package name");
            }
            _ => {}
        }
    }
    bail!("unterminated package record")
}

pub(super) fn unit(root: &Path, files: &Files, packages: &Value, lock: Option<&str>) -> Result<String> {
    let packages = packages.as_array().context("missing package list in Blood check")?;
    if let [Value::String(one)] = packages.as_slice() {
        ensure!(!one.is_empty(), "empty package name");
        return Ok(one.clone());
    }
    let lock = lock.context("select one Blood package or provide package.lock for its dependencies")?;
    ensure!(!files.keys().any(|file| file.ends_with("/package.blood")), "select a single root package");
    let manifest = fs::read_to_string(root.join("package.blood"))?;
    ensure!(files.get("package.blood") == Some(&sha(&manifest)), "package.blood changed while reading");
    let (tokens, _) = crate::blood::tokens(&manifest)?;
    let ["Package", "{", fields @ ..] = tokens.as_slice() else { bail!("expected a Package in package.blood") };
    let unit = name(fields)?;
    let (locked, _) = crate::blood::tokens(lock)?;
    ensure!(locked.starts_with(&["Lock", "{"]), "expected a Lock in package.lock");
    let mut deps = BTreeSet::new();
    for (i, pair) in locked.windows(2).enumerate() {
        if pair == ["LockedDep", "{"] {
            let dep = name(&locked[i + 2..])?;
            ensure!(dep != unit && deps.insert(dep), "ambiguous locked package {dep}");
        }
    }
    let mut seen = BTreeSet::new();
    for p in packages {
        let p = p.as_str().context("unexpected Blood package name")?;
        ensure!(seen.insert(p), "duplicate package in Blood check");
        ensure!(p == unit || deps.contains(p), "package {p} is outside the root and its lock");
    }
    ensure!(seen.contains(unit), "Blood did not check the root package {unit}");
    Ok(unit.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn root_is_neither_the_first_package_nor_the_first_name_field() -> Result<()> {
        let target = tempfile::tempdir()?;
        let dir = target.path();
        let manifest = r#"// name: "alpha"
            Package { deps: [Dep {name: "alpha"}] name: "zeta" }"#;
        fs::write(dir.join("package.blood"), manifest)?;
        let files = crate::package::sources(dir)?;
        let lock = r#"Lock { deps: [LockedDep {name: "alpha"}] }"#;
        let select = |p: Value, lock| unit(dir, &files, &p, lock);
        assert_eq!(select(json!(["alpha", "zeta"]), Some(lock))?, "zeta");
        assert_eq!(select(json!(["zeta", "alpha"]), Some(lock))?, "zeta");
        assert_eq!(select(json!(["zeta"]), None)?, "zeta");
        assert!(select(json!(["alpha", "zeta"]), None).is_err());
        assert!(select(json!(["alpha", "zeta"]), Some("Lock { deps: [] }")).is_err());
        assert!(select(json!(["alpha", "zeta"]), Some(r#"Lock { deps: [LockedDep {name: "alpha"} LockedDep {name: "alpha"}] }"#)).is_err());
        for bad in [json!([]), json!(["zeta", "zeta"]), json!(["zeta", null]), json!(["alpha", "other"]), json!(["zeta", "other"])] {
            assert!(select(bad, Some(lock)).is_err());
        }
        fs::write(dir.join("package.blood"), "Package { name: \"alpha\" }")?;
        assert!(select(json!(["zeta", "alpha"]), Some(lock)).is_err());
        Ok(())
    }

    #[test]
    fn a_changed_or_missing_lock_invalidates_the_snapshot() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let lock = r#"Lock { deps: [LockedDep {name: "alpha"}] }"#;
        let path = root.join("package.lock");
        fs::write(&path, lock)?;
        fs::write(root.join("package.blood"), r#"Package {name: "zeta"}"#)?;
        let compiler = root.join("compiler");
        fs::write(&compiler, "stub")?;
        let package = crate::package::Package {
            root: root.to_owned(),
            input: json!({"compiler_sha256":sha("stub"),"package_lock_sha256":sha(lock)}),
            files: crate::package::sources(root)?,
            definitions: vec![],
            compiler,
            unit: "zeta".into(),
            known: Default::default(),
        };
        package.unchanged()?;
        fs::write(&path, format!("{lock}\n"))?;
        assert!(package.unchanged().is_err());
        fs::remove_file(&path)?;
        assert!(package.unchanged().is_err());
        Ok(())
    }
}
