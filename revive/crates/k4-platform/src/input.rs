use crate::keys::{key_from_code, Key};
use std::io;
use std::os::unix::io::RawFd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyAction {
    Press,
    Release,
    Repeat,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub action: KeyAction,
    pub time_ms: u64,
}

const EV_KEY: u16 = 1;

/// Parse a 32-bit `struct input_event` (tv_sec i32, tv_usec i32, type u16, code u16, value i32).
pub fn parse_input_event(raw: &[u8; 16]) -> Option<KeyEvent> {
    let sec = i32::from_le_bytes(raw[0..4].try_into().ok()?);
    let usec = i32::from_le_bytes(raw[4..8].try_into().ok()?);
    let ty = u16::from_le_bytes(raw[8..10].try_into().ok()?);
    let code = u16::from_le_bytes(raw[10..12].try_into().ok()?);
    let value = i32::from_le_bytes(raw[12..16].try_into().ok()?);
    if ty != EV_KEY {
        return None;
    }
    let action = match value {
        1 => KeyAction::Press,
        0 => KeyAction::Release,
        2 => KeyAction::Repeat,
        _ => return None,
    };
    let time_ms = (sec.max(0) as u64) * 1000 + (usec.max(0) as u64) / 1000;
    Some(KeyEvent { key: key_from_code(code), action, time_ms })
}

/// Test bit `code` in an EVIOCGKEY bitmap.
pub fn key_bit_set(bitmap: &[u8], code: u16) -> bool {
    bitmap
        .get(code as usize / 8)
        .map_or(false, |b| b & (1 << (code % 8)) != 0)
}

/// EVIOCGKEY(len) = _IOC(_IOC_READ, 'E', 0x18, len)
fn eviocgkey(len: usize) -> libc::c_ulong {
    (2 << 30) | ((len as libc::c_ulong) << 16) | (0x45 << 8) | 0x18
}

pub struct InputReader {
    fds: Vec<RawFd>,
}

impl InputReader {
    /// Open all given evdev nodes non-blocking. Fails if any cannot be opened.
    pub fn open(paths: &[&str]) -> io::Result<Self> {
        let mut fds = Vec::new();
        for p in paths {
            let c = std::ffi::CString::new(*p)
                .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nul in path"))?;
            let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDONLY | libc::O_NONBLOCK | libc::O_CLOEXEC) };
            if fd < 0 {
                let e = io::Error::last_os_error();
                for f in &fds {
                    unsafe { libc::close(*f) };
                }
                return Err(e);
            }
            fds.push(fd);
        }
        Ok(InputReader { fds })
    }

    /// Wait up to `timeout_ms` (-1 = forever) and return all key events available.
    pub fn poll(&mut self, timeout_ms: i32) -> io::Result<Vec<KeyEvent>> {
        let mut pfds: Vec<libc::pollfd> =
            self.fds.iter().map(|&fd| libc::pollfd { fd, events: libc::POLLIN, revents: 0 }).collect();
        let n = unsafe { libc::poll(pfds.as_mut_ptr(), pfds.len() as libc::nfds_t, timeout_ms) };
        if n < 0 {
            let e = io::Error::last_os_error();
            return if e.kind() == io::ErrorKind::Interrupted { Ok(Vec::new()) } else { Err(e) };
        }
        let mut out = Vec::new();
        for p in pfds.iter().filter(|p| p.revents & libc::POLLIN != 0) {
            loop {
                let mut raw = [0u8; 16];
                let r = unsafe { libc::read(p.fd, raw.as_mut_ptr() as *mut libc::c_void, 16) };
                if r == 16 {
                    if let Some(ev) = parse_input_event(&raw) {
                        out.push(ev);
                    }
                } else if r < 0 {
                    let e = io::Error::last_os_error();
                    if e.kind() == io::ErrorKind::WouldBlock || e.kind() == io::ErrorKind::Interrupted {
                        break;
                    }
                    return Err(e);
                } else {
                    break;
                }
            }
        }
        Ok(out)
    }

    /// True if `code` is currently held on any opened device.
    pub fn key_held(&self, code: u16) -> io::Result<bool> {
        self.any_state(|keys| key_bit_set(keys, code))
    }

    /// True if any key is currently held on any opened device.
    pub fn any_key_held(&self) -> io::Result<bool> {
        self.any_state(|keys| keys.iter().any(|&b| b != 0))
    }

    /// `test` on each device's bitmap of held keys (EVIOCGKEY).
    fn any_state(&self, test: impl Fn(&[u8]) -> bool) -> io::Result<bool> {
        for &fd in &self.fds {
            let mut bm = [0u8; 64];
            let r = unsafe { libc::ioctl(fd, eviocgkey(64) as _, bm.as_mut_ptr()) };
            if r < 0 {
                return Err(io::Error::last_os_error());
            }
            if test(&bm) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

impl Drop for InputReader {
    fn drop(&mut self) {
        for &fd in &self.fds {
            unsafe { libc::close(fd) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::Key;
    #[test] fn parses_key_press_event() {
        let mut raw = [0u8; 16];
        raw[0..4].copy_from_slice(&5i32.to_le_bytes());
        raw[4..8].copy_from_slice(&250_000i32.to_le_bytes());
        raw[8..10].copy_from_slice(&1u16.to_le_bytes());
        raw[10..12].copy_from_slice(&158u16.to_le_bytes());
        raw[12..16].copy_from_slice(&1i32.to_le_bytes());
        let ev = parse_input_event(&raw).unwrap();
        assert_eq!((ev.key, ev.action, ev.time_ms), (Key::Back, KeyAction::Press, 5250));
    }
    #[test] fn ignores_non_key_events() { let mut raw = [0u8; 16]; raw[8] = 0; assert!(parse_input_event(&raw).is_none()); }
    #[test] fn key_bitmap() { let mut b = [0u8; 64]; b[158 / 8] = 1 << (158 % 8); assert!(key_bit_set(&b, 158)); assert!(!key_bit_set(&b, 157)); assert!(!key_bit_set(&b[..4], 158)); }
}
