use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::fsutil::write_atomic;

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[serde(tag = "kind")]
pub enum Handoff {
    Launch {
        app_id: String,
    },
    LaunchExternal {
        program: String,
        args: Vec<String>,
        handles_power: bool,
    },
    ReturnToStock,
}

pub fn write_handoff(path: &Path, h: &Handoff) -> io::Result<()> {
    let json = serde_json::to_vec(h).map_err(io::Error::other)?;
    write_atomic(path, &json)
}

/// Reads and always removes the hand-off file. `None` if missing or unparsable.
pub fn take_handoff(path: &Path) -> Option<Handoff> {
    let bytes = match fs::read(path) {
        Ok(b) => b,
        Err(e) => {
            if e.kind() != io::ErrorKind::NotFound {
                eprintln!("revive: handoff: cannot read {}: {e}", path.display());
            }
            return None;
        }
    };
    let parsed = serde_json::from_slice::<Handoff>(&bytes);
    if let Err(e) = fs::remove_file(path) {
        eprintln!("revive: handoff: cannot delete {}: {e}", path.display());
    }
    match parsed {
        Ok(h) => Some(h),
        Err(e) => {
            eprintln!("revive: handoff: ignoring unparsable {}: {e}", path.display());
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("revive-handoff-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d.join("next.json")
    }

    #[test]
    fn handoff_roundtrip() {
        let p = tmp("rt");
        write_handoff(&p, &Handoff::ReturnToStock).unwrap();
        assert_eq!(take_handoff(&p), Some(Handoff::ReturnToStock));
        assert!(!p.exists());
    }

    #[test]
    fn launch_external_json_shape() {
        let j = serde_json::to_string(&Handoff::LaunchExternal {
            program: "/a".into(),
            args: vec![],
            handles_power: true,
        })
        .unwrap();
        assert!(j.contains("\"kind\":\"LaunchExternal\""));
    }

    #[test]
    fn garbage_handoff_is_none() {
        let p = tmp("garbage");
        fs::write(&p, b"{\"kind\":\"Lau").unwrap();
        assert_eq!(take_handoff(&p), None);
        assert!(!p.exists());
    }

    #[test]
    fn missing_handoff_is_none() {
        let p = tmp("missing");
        assert_eq!(take_handoff(&p), None);
    }
}
