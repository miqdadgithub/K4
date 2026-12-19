//! Plain HTTP GET through BusyBox `wget` (the Kindle has no TLS-capable client).
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Past wget's own `-T`, how long a silent wget may run before it is killed.
const GRACE: Duration = Duration::from_secs(2);

/// `$REVIVE_WGET` if set (tests use a fake), else BusyBox `/usr/bin/wget`.
fn wget_path() -> PathBuf {
    std::env::var_os("REVIVE_WGET").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/bin/wget"))
}

/// The body at `url` (plain HTTP), via `wget -q -T <timeout_s> -O - <url>`.
pub fn http_get(url: &str, timeout_s: u32) -> io::Result<String> {
    http_get_with(&wget_path(), url, timeout_s)
}

/// `http_get` with the given wget. A failed start, a non-zero exit, a blank body, or no exit
/// within `timeout_s` plus 2 s (the process is then killed) are errors; blocks until then.
pub fn http_get_with(wget: &Path, url: &str, timeout_s: u32) -> io::Result<String> {
    let mut child = Command::new(wget)
        .args(["-q", "-T", &timeout_s.to_string(), "-O", "-", url])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    // wget's -T does not cover every stall (a DNS lookup), so it is also killed.
    // shortcut: output is read after exit, so a body over the pipe buffer (64 KB) times out; the weather APIs answer ~1 KB.
    let deadline = Instant::now() + Duration::from_secs(timeout_s.into()) + GRACE;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, format!("{url}: no answer in {timeout_s} s")));
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let (mut body, mut err) = (String::new(), String::new());
    if let Some(mut out) = child.stdout.take() {
        out.read_to_string(&mut body)?;
    }
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    if !status.success() {
        return Err(io::Error::other(format!("{url}: wget {status}: {}", err.trim())));
    }
    if body.trim().is_empty() {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, format!("{url}: empty answer")));
    }
    Ok(body)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use std::path::PathBuf;
    use std::time::Instant;

    /// An executable `sh` script named `name` in a fresh temp dir.
    fn script(name: &str, body: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("revive-http-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("wget");
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[test]
    fn body_comes_back_and_wget_gets_its_arguments() {
        let w = script("args", r#"echo "$@""#);
        assert_eq!(http_get_with(&w, "http://x/y?a=1&b=2", 15).unwrap(), "-q -T 15 -O - http://x/y?a=1&b=2\n");
    }

    #[test]
    fn failures_are_errors() {
        assert!(http_get_with(&script("exit", "echo partial; echo 'wget: bad address' >&2; exit 1"), "http://x", 15).is_err());
        assert!(http_get_with(&script("empty", "exit 0"), "http://x", 15).is_err());
        assert!(http_get_with(&script("blank", "echo '  '"), "http://x", 15).is_err());
        assert!(http_get_with(Path::new("/nonexistent/wget"), "http://x", 15).is_err());
    }

    #[test]
    fn a_hung_wget_is_killed() {
        let w = script("hang", "exec sleep 30");
        let t = Instant::now();
        let e = http_get_with(&w, "http://x", 0).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert!(t.elapsed().as_secs() < 10, "{:?}", t.elapsed());
    }

    /// The only test that sets `REVIVE_WGET`.
    #[test]
    fn revive_wget_names_the_program() {
        let w = script("env", "echo fake");
        std::env::set_var("REVIVE_WGET", &w);
        assert_eq!(http_get("http://x", 15).unwrap(), "fake\n");
    }
}
