use std::fs;
use std::path::{Path, PathBuf};

use toml_edit::DocumentMut;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Placement {
    Tab,
    More,
}

#[derive(Clone, PartialEq, Debug)]
pub struct AppManifest {
    pub id: String,
    pub name: String,
    /// Absolute after resolve.
    pub exec: PathBuf,
    pub args: Vec<String>,
    pub icon: Option<PathBuf>,
    pub placement: Placement,
    pub handles_power: bool,
}

fn resolve(dir: &Path, p: &str) -> PathBuf {
    let p = Path::new(p);
    if p.is_absolute() {
        p.to_path_buf()
    } else {
        dir.join(p)
    }
}

fn req_string(doc: &DocumentMut, key: &str) -> Result<String, String> {
    match doc.get(key) {
        None => Err(format!("missing `{key}`")),
        Some(item) => match item.as_str() {
            Some("") => Err(format!("`{key}` is empty")),
            Some(s) => Ok(s.to_string()),
            None => Err(format!("`{key}` must be a string")),
        },
    }
}

pub fn parse_manifest(dir: &Path, text: &str) -> Result<AppManifest, String> {
    let doc: DocumentMut = text.parse().map_err(|e| format!("invalid TOML: {e}"))?;
    let id = req_string(&doc, "id")?;
    let name = req_string(&doc, "name")?;
    let exec = resolve(dir, &req_string(&doc, "exec")?);

    let args = match doc.get("args") {
        None => Vec::new(),
        Some(item) => {
            let arr = item
                .as_array()
                .ok_or_else(|| "`args` must be an array of strings".to_string())?;
            arr.iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_string)
                        .ok_or_else(|| "`args` must be an array of strings".to_string())
                })
                .collect::<Result<Vec<_>, _>>()?
        }
    };

    let icon = match doc.get("icon") {
        None => None,
        Some(item) => Some(resolve(
            dir,
            item.as_str().ok_or_else(|| "`icon` must be a string".to_string())?,
        )),
    };

    let placement = match doc.get("placement") {
        None => Placement::More,
        Some(item) => match item.as_str() {
            Some("tab") => Placement::Tab,
            Some(_) => Placement::More,
            None => return Err("`placement` must be a string".to_string()),
        },
    };

    let handles_power = match doc.get("handles_power") {
        None => false,
        Some(item) => item
            .as_bool()
            .ok_or_else(|| "`handles_power` must be a boolean".to_string())?,
    };

    Ok(AppManifest { id, name, exec, args, icon, placement, handles_power })
}

pub fn scan_apps(apps_dir: &Path) -> Vec<AppManifest> {
    let entries = match fs::read_dir(apps_dir) {
        Ok(e) => e,
        Err(_) => return Vec::new(),
    };
    let mut found = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let file = dir.join("app.toml");
        let text = match fs::read_to_string(&file) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("revive: manifest: skipping {}: {e}", file.display());
                continue;
            }
        };
        match parse_manifest(&dir, &text) {
            Ok(m) if m.exec.exists() => found.push(m),
            Ok(m) => eprintln!(
                "revive: manifest: skipping {}: exec {} does not exist",
                file.display(),
                m.exec.display()
            ),
            Err(e) => eprintln!("revive: manifest: skipping {}: {e}", file.display()),
        }
    }
    found.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.id.cmp(&b.id)));
    let mut seen = std::collections::HashSet::new();
    found.retain(|m| {
        let fresh = seen.insert(m.id.clone());
        if !fresh {
            eprintln!("revive: manifest: duplicate id `{}` ignored", m.id);
        }
        fresh
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmpdir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("revive-manifest-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn manifest_resolves_relative_exec() {
        let m = parse_manifest(
            Path::new("/mnt/us/revive/apps/x"),
            "id=\"x\"\nname=\"X\"\nexec=\"run.sh\"\n",
        )
        .unwrap();
        assert_eq!(m.exec, PathBuf::from("/mnt/us/revive/apps/x/run.sh"));
        assert_eq!(m.placement, Placement::More);
        assert!(!m.handles_power);
        assert!(m.args.is_empty());
    }

    #[test]
    fn manifest_missing_exec_is_error() {
        assert!(parse_manifest(Path::new("/x"), "id=\"x\"\nname=\"X\"\n").is_err());
    }

    #[test]
    fn manifest_bad_types_and_empty_are_errors() {
        let d = Path::new("/x");
        assert!(parse_manifest(d, "id=3\nname=\"X\"\nexec=\"a\"\n").is_err());
        assert!(parse_manifest(d, "id=\"\"\nname=\"X\"\nexec=\"a\"\n").is_err());
        assert!(parse_manifest(d, "id=\"x\"\nname=\"\"\nexec=\"a\"\n").is_err());
        assert!(parse_manifest(d, "id=\"x\"\nname=\"X\"\nexec=\"a\"\nargs=[1]\n").is_err());
        assert!(parse_manifest(d, "id=\"x\"\nname=\"X\"\nexec=\"a\"\nargs=\"s\"\n").is_err());
    }

    #[test]
    fn manifest_full_fields() {
        let m = parse_manifest(
            Path::new("/d"),
            "id=\"x\"\nname=\"X\"\nexec=\"/abs/run\"\nargs=[\"-a\",\"b\"]\nicon=\"i.png\"\nplacement=\"tab\"\nhandles_power=true\n",
        )
        .unwrap();
        assert_eq!(m.exec, PathBuf::from("/abs/run"));
        assert_eq!(m.args, vec!["-a", "b"]);
        assert_eq!(m.icon, Some(PathBuf::from("/d/i.png")));
        assert_eq!(m.placement, Placement::Tab);
        assert!(m.handles_power);
    }

    #[test]
    fn scan_skips_broken_and_missing_exec() {
        let apps = tmpdir("scan");
        let good = apps.join("good");
        fs::create_dir_all(&good).unwrap();
        fs::write(good.join("run.sh"), "#!/bin/sh\n").unwrap();
        fs::write(good.join("app.toml"), "id=\"good\"\nname=\"Good\"\nexec=\"run.sh\"\n").unwrap();
        let broken = apps.join("broken");
        fs::create_dir_all(&broken).unwrap();
        fs::write(broken.join("app.toml"), "id = [[[").unwrap();
        let ghost = apps.join("ghost");
        fs::create_dir_all(&ghost).unwrap();
        fs::write(ghost.join("app.toml"), "id=\"ghost\"\nname=\"Ghost\"\nexec=\"nope.sh\"\n").unwrap();
        fs::write(apps.join("stray-file"), "x").unwrap();
        let v = scan_apps(&apps);
        assert_eq!(v.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["good"]);
    }

    #[test]
    fn scan_missing_dir_is_empty_and_dupes_keep_first() {
        assert!(scan_apps(&std::env::temp_dir().join("revive-no-such-dir-xyz")).is_empty());
        let apps = tmpdir("dupes");
        for (dir, name) in [("a", "Alpha"), ("b", "Beta")] {
            let d = apps.join(dir);
            fs::create_dir_all(&d).unwrap();
            fs::write(d.join("run"), "").unwrap();
            fs::write(d.join("app.toml"), format!("id=\"same\"\nname=\"{name}\"\nexec=\"run\"\n")).unwrap();
        }
        let v = scan_apps(&apps);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name, "Alpha");
    }
}
