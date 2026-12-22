//! Platform layer for the Kindle 4: frames, keys, input, e-ink framebuffer, lipc.
pub mod einkfb;
pub mod frame;
pub mod geom;
pub mod http;
pub mod input;
pub mod keys;
pub mod lipc;
pub mod status;
pub mod system;
pub mod wifi;

pub use einkfb::{
    restore_driver_defaults_at, set_skip_buffers_equal, set_skip_buffers_equal_at, set_update_mode, set_update_mode_at,
    set_update_override, set_update_override_at, to_device_byte, Display, EinkFb, Refresh, UpdateMode, SKIP_BUFFERS_EQUAL_PATH,
    UPDATE_OVERRIDE_PATH,
};
pub use frame::GrayFrame;
pub use geom::Rect;
pub use http::{http_get, http_get_with};
pub use input::{key_bit_set, parse_input_event, InputReader, KeyAction, KeyEvent};
pub use keys::{key_from_code, Key};
pub use lipc::{lipc_get_int, lipc_get_str, lipc_set_int, parse_lipc_int};
pub use status::{read_status, wifi_state_from_cm, DeviceStatus, WifiState};
pub use system::{Runner, System};
pub use wifi::Network;

/// A file as memory: only the parts that are read take any. It stays mapped until the
/// program ends, so use it for files that nothing changes meanwhile (fonts).
pub fn map_file(path: &std::path::Path) -> std::io::Result<&'static [u8]> {
    use std::os::fd::AsRawFd;
    let file = std::fs::File::open(path)?;
    let len = file.metadata()?.len() as usize;
    // SAFETY: a private read-only mapping of an open file, never unmapped.
    unsafe {
        let at = libc::mmap(std::ptr::null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, file.as_raw_fd(), 0);
        if at == libc::MAP_FAILED {
            return Err(std::io::Error::last_os_error());
        }
        Ok(std::slice::from_raw_parts(at.cast(), len))
    }
}

/// The signals revive-session sends home for powerd's events: sleep, wake, shutdown pending.
pub const POWER_SIGNALS: [libc::c_int; 3] = [libc::SIGUSR1, libc::SIGUSR2, libc::SIGHUP];

/// Blocks (`libc::SIG_BLOCK`) or unblocks (`libc::SIG_UNBLOCK`) `POWER_SIGNALS` for the
/// calling thread. Async-signal-safe, so it may run between fork and exec.
pub fn mask_power_signals(how: libc::c_int) -> std::io::Result<()> {
    // SAFETY: a zeroed sigset_t is filled by sigemptyset before use.
    unsafe {
        let mut set: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for sig in POWER_SIGNALS {
            libc::sigaddset(&mut set, sig);
        }
        match libc::pthread_sigmask(how, &set, std::ptr::null_mut()) {
            0 => Ok(()),
            e => Err(std::io::Error::from_raw_os_error(e)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether `sig` is blocked in the calling thread.
    fn blocked(sig: libc::c_int) -> bool {
        unsafe {
            let mut cur: libc::sigset_t = std::mem::zeroed();
            libc::pthread_sigmask(libc::SIG_BLOCK, std::ptr::null(), &mut cur);
            libc::sigismember(&cur, sig) == 1
        }
    }

    #[test]
    fn power_signals_block_and_unblock() {
        mask_power_signals(libc::SIG_BLOCK).unwrap();
        assert!(POWER_SIGNALS.iter().all(|&s| blocked(s)));
        assert!(!blocked(libc::SIGTERM));
        mask_power_signals(libc::SIG_UNBLOCK).unwrap();
        assert!(POWER_SIGNALS.iter().all(|&s| !blocked(s)));
    }
}
