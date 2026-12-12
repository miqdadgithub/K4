use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

/// Write `bytes` to `path` atomically: write `<path>.tmp` (suffix appended), fsync, rename over `path`.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut tmp_name = path.as_os_str().to_owned();
    tmp_name.push(".tmp");
    let tmp = std::path::PathBuf::from(tmp_name);
    let res = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
        return res;
    }
    // Best effort: persist the rename itself.
    if let Some(dir) = path.parent() {
        let dir = if dir.as_os_str().is_empty() { Path::new(".") } else { dir };
        if let Ok(d) = File::open(dir) {
            let _ = d.sync_all();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn atomic_write_leaves_no_tmp() {
        let d = std::env::temp_dir().join(format!("revive-fs-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let f = d.join("x.toml");
        write_atomic(&f, b"hi").unwrap();
        assert_eq!(fs::read(&f).unwrap(), b"hi");
        assert!(!d.join("x.toml.tmp").exists());
        fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn atomic_tmp_appends_suffix() {
        let d = std::env::temp_dir().join(format!("revive-fs-sfx-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("x.tmp"), b"keep").unwrap();
        write_atomic(&d.join("x.ics"), b"data").unwrap();
        assert_eq!(fs::read(d.join("x.tmp")).unwrap(), b"keep");
        assert!(!d.join("x.ics.tmp").exists());
        assert_eq!(fs::read(d.join("x.ics")).unwrap(), b"data");
        fs::remove_dir_all(&d).ok();
    }
}
