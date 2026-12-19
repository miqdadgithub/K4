use std::io;
use std::process::Command;

pub(crate) const GET: &str = "/usr/bin/lipc-get-prop";
pub(crate) const SET: &str = "/usr/bin/lipc-set-prop";

pub(crate) fn run(cmd: &str, args: &[&str]) -> io::Result<String> {
    let out = Command::new(cmd).args(args).output()?;
    if !out.status.success() {
        return Err(io::Error::other(format!("{cmd} exited with {}", out.status)));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

pub fn parse_lipc_int(out: &str) -> Option<i64> {
    out.trim().parse().ok()
}

pub fn lipc_get_int(service: &str, prop: &str) -> io::Result<i64> {
    let out = run(GET, &["-i", service, prop])?;
    parse_lipc_int(&out).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("bad lipc int: {out:?}")))
}

pub fn lipc_get_str(service: &str, prop: &str) -> io::Result<String> {
    Ok(run(GET, &["-s", service, prop])?.trim_end_matches('\n').to_string())
}

pub fn lipc_set_int(service: &str, prop: &str, v: i64) -> io::Result<()> {
    run(SET, &["-i", service, prop, &v.to_string()]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn lipc_int_output() { assert_eq!(parse_lipc_int("87\n"), Some(87)); assert_eq!(parse_lipc_int("oops"), None); }
}
