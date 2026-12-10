use crate::frame::GrayFrame;
use crate::geom::Rect;
use std::io;
use std::os::unix::io::RawFd;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    Partial,
    Full,
}

pub trait Display {
    fn size(&self) -> (u32, u32);
    fn present(&mut self, frame: &GrayFrame, rect: Rect, mode: Refresh) -> io::Result<()>;
}

/// The Kindle 4 framebuffer is inverted: device byte = 255 - grey.
pub fn to_device_byte(grey: u8) -> u8 {
    255 - grey
}

/// Driver switch that makes `which_fx = 0` updates real partial (non-flashing) updates.
/// The stock framework sets it; with the framework stopped it reads 0 and every update
/// flashes the whole screen.
pub const UPDATE_OVERRIDE_PATH: &str = "/sys/devices/platform/eink_fb.0/override_upd_mode";

/// Writes "1" (on) or "0" (off) to the e-ink driver's `override_upd_mode`.
pub fn set_update_override(on: bool) -> io::Result<()> {
    set_update_override_at(std::path::Path::new(UPDATE_OVERRIDE_PATH), on)
}

/// As `set_update_override`, for a given path (tests).
pub fn set_update_override_at(path: &std::path::Path, on: bool) -> io::Result<()> {
    std::fs::write(path, if on { "1" } else { "0" })
}

const FBIOGET_VSCREENINFO: libc::c_ulong = 0x4600;
const FBIOGET_FSCREENINFO: libc::c_ulong = 0x4602;
const FBIO_EINK_UPDATE_DISPLAY_AREA: libc::c_ulong = 18141;

/// `struct fb_var_screeninfo` (linux/fb.h): 40 u32 words; only xres/yres are used.
#[repr(C)]
struct VarScreenInfo {
    xres: u32,
    yres: u32,
    rest: [u32; 38],
}

/// `struct fb_fix_screeninfo` (linux/fb.h).
#[repr(C)]
struct FixScreenInfo {
    id: [u8; 16],
    smem_start: libc::c_ulong,
    smem_len: u32,
    type_: u32,
    type_aux: u32,
    visual: u32,
    xpanstep: u16,
    ypanstep: u16,
    ywrapstep: u16,
    line_length: u32,
    mmio_start: libc::c_ulong,
    mmio_len: u32,
    accel: u32,
    capabilities: u16,
    reserved: [u16; 2],
}

#[repr(C)]
struct UpdateArea {
    x1: libc::c_int,
    y1: libc::c_int,
    x2: libc::c_int,
    y2: libc::c_int,
    which_fx: libc::c_int,
    buffer: *mut u8,
}

pub struct EinkFb {
    fd: RawFd,
    width: u32,
    height: u32,
    stride: u32,
}

impl EinkFb {
    pub fn open(path: &str) -> io::Result<Self> {
        let c = std::ffi::CString::new(path)
            .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "nul in path"))?;
        let fd = unsafe { libc::open(c.as_ptr(), libc::O_RDWR | libc::O_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let mut var: VarScreenInfo = unsafe { std::mem::zeroed() };
        let mut fix: FixScreenInfo = unsafe { std::mem::zeroed() };
        let r1 = unsafe { libc::ioctl(fd, FBIOGET_VSCREENINFO as _, &mut var) };
        let r2 = unsafe { libc::ioctl(fd, FBIOGET_FSCREENINFO as _, &mut fix) };
        if r1 < 0 || r2 < 0 {
            let e = io::Error::last_os_error();
            unsafe { libc::close(fd) };
            return Err(e);
        }
        Ok(EinkFb { fd, width: var.xres, height: var.yres, stride: fix.line_length })
    }
}

impl Display for EinkFb {
    fn size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    fn present(&mut self, frame: &GrayFrame, rect: Rect, mode: Refresh) -> io::Result<()> {
        let screen = Rect { x: 0, y: 0, w: self.width.min(frame.width) as i32, h: self.height.min(frame.height) as i32 };
        let r = match rect.intersect(screen) {
            Some(r) => r,
            None => return Ok(()),
        };
        let mut row = vec![0u8; r.w as usize];
        for y in r.y..r.y + r.h {
            let start = y as usize * frame.width as usize + r.x as usize;
            for (d, s) in row.iter_mut().zip(&frame.pixels[start..start + r.w as usize]) {
                *d = to_device_byte(*s);
            }
            let off = y as i64 * self.stride as i64 + r.x as i64;
            let n = unsafe { libc::pwrite(self.fd, row.as_ptr() as *const libc::c_void, row.len(), off as libc::off_t) };
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            if n as usize != row.len() {
                return Err(io::Error::new(io::ErrorKind::WriteZero, "short framebuffer write"));
            }
        }
        let mut ua = UpdateArea {
            x1: r.x,
            y1: r.y,
            x2: r.x + r.w,
            y2: r.y + r.h,
            which_fx: if mode == Refresh::Full { 1 } else { 0 },
            buffer: std::ptr::null_mut(),
        };
        let rc = unsafe { libc::ioctl(self.fd, FBIO_EINK_UPDATE_DISPLAY_AREA as _, &mut ua) };
        if rc < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for EinkFb {
    fn drop(&mut self) {
        unsafe { libc::close(self.fd) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn update_override_writes_flag() {
        let p = std::env::temp_dir().join(format!("revive-override-{}", std::process::id()));
        set_update_override_at(&p, true).unwrap(); assert_eq!(std::fs::read_to_string(&p).unwrap(), "1");
        set_update_override_at(&p, false).unwrap(); assert_eq!(std::fs::read_to_string(&p).unwrap(), "0");
        std::fs::remove_file(&p).ok();
        assert!(set_update_override_at(std::path::Path::new("/nonexistent-dir/x"), true).is_err());
    }
    #[test] fn device_bytes_are_inverted() { assert_eq!(to_device_byte(0), 255); assert_eq!(to_device_byte(255), 0); }
}
