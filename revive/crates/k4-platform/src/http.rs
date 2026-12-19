//! Plain HTTP GET through BusyBox `wget` (the Kindle has no TLS-capable client).
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// `$REVIVE_WGET` if set (tests use a fake), else BusyBox `/usr/bin/wget`.
fn wget_path() -> PathBuf {
    std::env::var_os("REVIVE_WGET").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/bin/wget"))
}

/// The body at `url` (plain HTTP), via `wget -q -O - <url>`, killed after `timeout_s`.
pub fn http_get(url: &str, timeout_s: u32) -> io::Result<String> {
    http_get_with(&wget_path(), url, timeout_s)
}

/// `http_get` with the given wget. A failed start, a non-zero exit, a blank body, or no exit
/// within `timeout_s` (the process is then killed) are errors; blocks until then.
pub fn http_get_with(wget: &Path, url: &str, timeout_s: u32) -> io::Result<String> {
    let mut cmd = Command::new(wget);
    cmd.args(["-q", "-O", "-", url]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    // wget dies with its caller (home exits for a hand-off mid-fetch). The signal comes when
    // the calling thread ends, which is never before this function returns.
    let parent = std::process::id();
    // SAFETY: prctl and getppid are async-signal-safe; nothing else runs before exec.
    unsafe {
        cmd.pre_exec(move || {
            if libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL as libc::c_ulong) != 0 || libc::getppid() as u32 != parent {
                return Err(io::Error::other("the caller is gone"));
            }
            Ok(())
        });
    }
    let mut child = cmd.spawn()?;
    // The Kindle's BusyBox 1.7.2 wget has no -T, so the timeout is this kill.
    // shortcut: output is read after exit, so a body over the pipe buffer (64 KB) times out; the weather APIs answer ~1 KB.
    let deadline = Instant::now() + Duration::from_secs(timeout_s.into());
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
    use std::io::Write;
    use std::path::PathBuf;
    use std::time::Instant;

    /// An executable `sh` script named `name` in a fresh temp dir. Another process writes it:
    /// a file written here may still be open in a child another test just forked, and
    /// running it would then fail with "Text file busy".
    fn script(name: &str, body: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("revive-http-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let p = d.join("wget");
        let mut sh = Command::new("sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(&p).stdin(Stdio::piped()).spawn().unwrap();
        sh.stdin.take().unwrap().write_all(format!("#!/bin/sh\n{body}\n").as_bytes()).unwrap();
        assert!(sh.wait().unwrap().success());
        p
    }

    #[test]
    fn body_comes_back_and_wget_gets_its_arguments() {
        let w = script("args", r#"echo "$@""#);
        assert_eq!(http_get_with(&w, "http://x/y?a=1&b=2", 15).unwrap(), "-q -O - http://x/y?a=1&b=2\n");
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
        let e = http_get_with(&w, "http://x", 1).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        let took = t.elapsed().as_millis();
        assert!((1000..5000).contains(&took), "{took} ms");
    }

    /// Run as a child process by `wget_dies_with_home`: starts a fetch from the hung fake
    /// wget in `$REVIVE_HTTP_CHILD`, then exits under it. Does nothing otherwise.
    #[test]
    fn child_that_exits_during_a_fetch() {
        let Some(w) = std::env::var_os("REVIVE_HTTP_CHILD") else { return };
        std::thread::spawn(move || http_get_with(Path::new(&w), "http://x", 30));
        std::thread::sleep(std::time::Duration::from_millis(500));
        std::process::exit(0);
    }

    #[test]
    fn wget_dies_with_home() {
        let w = script("orphan", r#"echo $$ > "$(dirname "$0")/pid"; exec sleep 30"#);
        let status = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "http::tests::child_that_exits_during_a_fetch"])
            .env("REVIVE_HTTP_CHILD", &w)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .unwrap();
        assert!(status.success());
        let pid = std::fs::read_to_string(w.with_file_name("pid")).unwrap();
        // Gone, or a zombie waiting for init to reap it.
        let alive = || std::fs::read_to_string(format!("/proc/{}/stat", pid.trim())).is_ok_and(|s| !s.contains(") Z "));
        let t = Instant::now();
        while alive() && t.elapsed().as_secs() < 5 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        assert!(!alive(), "the fake wget {} outlived its parent", pid.trim());
    }

    /// The only test that sets `REVIVE_WGET`.
    #[test]
    fn revive_wget_names_the_program() {
        let w = script("env", "echo fake");
        std::env::set_var("REVIVE_WGET", &w);
        assert_eq!(http_get("http://x", 15).unwrap(), "fake\n");
    }
}
