//! The Wi-Fi switch and the power commands, run through an injectable command runner so
//! tests never touch the real system.
use crate::lipc::{parse_lipc_int, GET, SET};
use std::io;
use std::path::Path;
use std::rc::Rc;

/// Runs `program` with `args` and returns its standard output; a failed start or a
/// non-zero exit is an error.
pub type Runner = Rc<dyn Fn(&str, &[&str]) -> io::Result<String>>;

const WIFI: [&str; 3] = ["-i", "com.lab126.cmd", "wirelessEnable"];
const SHUTDOWN: &str = "/sbin/shutdown";
const RMMOD: &str = "/sbin/rmmod";

#[derive(Clone)]
pub struct System {
    run: Runner,
}

impl System {
    pub fn new(run: Runner) -> Self {
        System { run }
    }

    pub(crate) fn run(&self, program: &str, args: &[&str]) -> io::Result<String> {
        (self.run)(program, args)
    }

    /// Runs the real commands.
    pub fn real() -> Self {
        Self::new(Rc::new(crate::lipc::run))
    }

    /// Every command fails (host tools, tests that do not use it).
    pub fn unavailable() -> Self {
        Self::new(Rc::new(|p: &str, _: &[&str]| Err(io::Error::new(io::ErrorKind::Unsupported, format!("{p}: not available here")))))
    }

    /// Whether the Wi-Fi radio is switched on (`wirelessEnable`).
    pub fn wifi_enabled(&self) -> io::Result<bool> {
        let out = (self.run)(GET, &WIFI)?;
        let v = parse_lipc_int(&out).ok_or_else(|| io::Error::new(io::ErrorKind::InvalidData, format!("bad lipc int: {out:?}")))?;
        Ok(v != 0)
    }

    /// Whether powerd is in its screensaver (`state` is `screenSaver`, else `active`).
    pub fn screen_saver(&self) -> io::Result<bool> {
        Ok((self.run)(GET, &["-s", "com.lab126.powerd", "state"])?.trim() == "screenSaver")
    }

    pub fn set_wifi(&self, on: bool) -> io::Result<()> {
        (self.run)(SET, &[WIFI[0], WIFI[1], WIFI[2], if on { "1" } else { "0" }]).map(drop)
    }

    /// Whether the USB cable offers the Kindle as a drive (else as a network card). While a
    /// computer holds the drive, volumd is in drive mode and powerd ignores the power button.
    pub fn set_usb_drive(&self, on: bool) -> io::Result<()> {
        let (network, old_module) = if on { ("0", "g_ether") } else { ("1", "g_file_storage") };
        (self.run)(SET, &["-i", "com.lab126.volumd", "useUsbForNetwork", network])?;
        // With a computer connected, volumd changes over only once the old module is gone;
        // without one it has done so already and this fails.
        let _ = (self.run)(RMMOD, &[old_module]);
        Ok(())
    }

    /// Runs Revive's `system.sh` (it says itself what each word does). It prints nothing when
    /// it worked, else the reason in words for the screen.
    pub fn script(&self, script: &Path, args: &[&str]) -> Result<(), String> {
        let path = script.to_string_lossy();
        let words: Vec<&str> = std::iter::once(&*path).chain(args.iter().copied()).collect();
        match (self.run)("/bin/sh", &words) {
            Ok(out) if out.trim().is_empty() => Ok(()),
            Ok(out) => Err(out.trim().to_string()),
            Err(e) => Err(e.to_string()),
        }
    }

    /// `shutdown` hands the restart to init and returns, so its failure can be reported.
    pub fn restart(&self) -> io::Result<()> {
        (self.run)(SHUTDOWN, &["-r", "now"]).map(drop)
    }

    pub fn power_off(&self) -> io::Result<()> {
        (self.run)(SHUTDOWN, &["-h", "now"]).map(drop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    /// A system whose commands answer `out` and are recorded as one line each.
    fn fake(out: &'static str) -> (System, Rc<RefCell<Vec<String>>>) {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let sys = System::new(Rc::new(move |p: &str, a: &[&str]| {
            l.borrow_mut().push(format!("{p} {}", a.join(" ")));
            Ok(out.to_string())
        }));
        (sys, log)
    }

    #[test]
    fn wifi_state_is_read_with_lipc() {
        let (sys, log) = fake("1\n");
        assert!(sys.wifi_enabled().unwrap());
        assert_eq!(log.borrow()[0], "/usr/bin/lipc-get-prop -i com.lab126.cmd wirelessEnable");
        assert!(!fake("0\n").0.wifi_enabled().unwrap());
        assert!(fake("oops").0.wifi_enabled().is_err());
        assert!(System::unavailable().wifi_enabled().is_err());
    }

    #[test]
    fn powerd_state_is_read_with_lipc() {
        let (sys, log) = fake("screenSaver\n");
        assert!(sys.screen_saver().unwrap());
        assert_eq!(log.borrow()[0], "/usr/bin/lipc-get-prop -s com.lab126.powerd state");
        assert!(!fake("active\n").0.screen_saver().unwrap());
        assert!(System::unavailable().screen_saver().is_err());
    }

    #[test]
    fn the_usb_drive_switch_also_works_with_a_computer_connected() {
        let (sys, log) = fake("");
        sys.set_usb_drive(false).unwrap();
        sys.set_usb_drive(true).unwrap();
        assert_eq!(
            *log.borrow(),
            [
                "/usr/bin/lipc-set-prop -i com.lab126.volumd useUsbForNetwork 1",
                "/sbin/rmmod g_file_storage",
                "/usr/bin/lipc-set-prop -i com.lab126.volumd useUsbForNetwork 0",
                "/sbin/rmmod g_ether",
            ]
        );
        // volumd may have taken the module out itself; without volumd it is left alone.
        let no_module = System::new(Rc::new(|p: &str, _: &[&str]| if p == RMMOD { Err(io::Error::other("not loaded")) } else { Ok(String::new()) }));
        assert!(no_module.set_usb_drive(false).is_ok());
        assert!(System::unavailable().set_usb_drive(false).is_err());
    }

    #[test]
    fn what_the_script_prints_is_the_reason_it_failed() {
        let (sys, log) = fake("\n");
        assert_eq!(sys.script(Path::new("/x/system.sh"), &["remote", "on"]), Ok(()));
        assert_eq!(log.borrow()[0], "/bin/sh /x/system.sh remote on");
        assert_eq!(fake("No key yet\n").0.script(Path::new("/x"), &[]), Err("No key yet".into()));
        assert!(System::unavailable().script(Path::new("/x"), &[]).is_err());
    }

    #[test]
    fn wifi_switch_and_power_commands() {
        let (sys, log) = fake("");
        sys.set_wifi(false).unwrap();
        sys.set_wifi(true).unwrap();
        sys.restart().unwrap();
        sys.power_off().unwrap();
        assert_eq!(
            *log.borrow(),
            [
                "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 0",
                "/usr/bin/lipc-set-prop -i com.lab126.cmd wirelessEnable 1",
                "/sbin/shutdown -r now",
                "/sbin/shutdown -h now",
            ]
        );
        assert!(System::unavailable().restart().is_err());
    }
}
