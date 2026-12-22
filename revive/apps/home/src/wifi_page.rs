//! The network list of Settings → Wi-Fi: looks for networks, connects, and says how it went.
//! The Kindle's Wi-Fi service does the work; `poll` (once a second) asks it for the result.
use ink_ui::{fill, tr};
use k4_platform::{Network, System};
use std::time::{Duration, Instant};

/// Just switched on, the radio needs some seconds before it finds anything.
const LOOKS_FOR: Duration = Duration::from_secs(15);
/// The search starts a moment after it was asked for; until then the list is an old one.
const STARTS_WITHIN: Duration = Duration::from_secs(3);
/// A wrong password gives no answer, only silence.
const JOINS_WITHIN: Duration = Duration::from_secs(25);

pub struct WifiPage {
    system: System,
    /// `None` while looking.
    networks: Option<Vec<Network>>,
    /// The search was seen running, so its end brings a new list.
    started: bool,
    current: Option<String>,
    /// When looking or connecting began.
    since: Instant,
    /// The network being connected to, and whether it was saved just for this.
    joining: Option<(String, bool)>,
    /// Its saved password did not work: ask for it.
    failed: Option<String>,
}

/// What Select on a network does.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    Password,
    Say(String),
    Connecting,
}

impl WifiPage {
    pub fn open(system: System, now: Instant) -> Self {
        let _ = system.wifi_scan();
        WifiPage { system, networks: None, started: false, current: None, since: now, joining: None, failed: None }
    }

    pub fn networks(&self) -> &[Network] {
        self.networks.as_deref().unwrap_or_default()
    }

    pub fn detail(&self, i: usize) -> Option<String> {
        let n = self.networks().get(i)?;
        let text = match &self.joining {
            Some((name, _)) if *name == n.name => "Connecting…",
            None if self.current.as_ref() == Some(&n.name) => "Connected",
            _ if self.failed.as_ref() == Some(&n.name) => "Needs a password",
            _ if n.known => "Saved",
            _ if n.secured => "Needs a password",
            _ => "Open",
        };
        Some(tr(text).into())
    }

    /// The line shown in place of the list.
    pub fn note(&self) -> &'static str {
        tr(if self.networks.is_none() { "Looking for networks…" } else { "No networks found" })
    }

    pub fn select(&mut self, i: usize, now: Instant) -> Choice {
        let Some(n) = self.networks().get(i).cloned() else { return Choice::Connecting };
        if self.current.as_ref() == Some(&n.name) && self.joining.is_none() {
            return Choice::Say(fill("Connected to {1}", &[&n.name]));
        }
        if self.failed.as_ref() == Some(&n.name) || (n.secured && !n.known) {
            return Choice::Password;
        }
        self.join(i, None, now)
    }

    /// Connects, with a password just typed or without one.
    pub fn join(&mut self, i: usize, password: Option<&str>, now: Instant) -> Choice {
        let Some(n) = self.networks().get(i).cloned() else { return Choice::Connecting };
        let new = password.is_some() || !n.known;
        let started = if new { self.system.wifi_save(&n.name, password) } else { Ok(()) }.and_then(|()| self.system.wifi_connect(&n.name));
        if let Err(e) = started {
            return Choice::Say(fill("Could not connect: {1}", &[&e]));
        }
        self.failed = None;
        self.joining = Some((n.name, new));
        self.since = now;
        Choice::Connecting
    }

    /// `Some` when the page changed, with a line to show if there is something to say.
    pub fn poll(&mut self, now: Instant) -> Option<Option<String>> {
        let waited = now.saturating_duration_since(self.since);
        if self.networks.is_none() {
            let running = self.system.wifi_scanning().unwrap_or(false);
            self.started |= running;
            if waited < LOOKS_FOR && (running || (!self.started && waited < STARTS_WITHIN)) {
                return None;
            }
            let mut found = self.system.wifi_networks().unwrap_or_default();
            if waited < LOOKS_FOR && found.is_empty() {
                let _ = self.system.wifi_scan();
                return None;
            }
            self.current = self.system.wifi_current().ok().flatten();
            found.sort_by_key(|n| Some(&n.name) != self.current.as_ref());
            self.networks = Some(found);
            return Some(None);
        }
        let (name, new) = self.joining.clone()?;
        self.current = self.system.wifi_current().ok().flatten();
        let joined = self.current.as_ref() == Some(&name);
        if !joined && waited < JOINS_WITHIN {
            return None;
        }
        self.joining = None;
        let secured = match self.networks.iter_mut().flatten().find(|n| n.name == name) {
            Some(n) => {
                n.known = joined || !new;
                n.secured
            }
            None => false,
        };
        if joined {
            return Some(Some(fill("Connected to {1}", &[&name])));
        }
        if new {
            // A wrong password must not stay saved.
            let _ = self.system.wifi_forget(&name);
        }
        Some(Some(match (secured, new) {
            (true, true) => tr("No connection. Is the password right?").into(),
            (true, false) => {
                self.failed = Some(name);
                tr("No connection. Select it again to type a new password.").into()
            }
            _ => fill("No connection to {1}", &[&name]),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    #[derive(Default)]
    struct Service {
        scanning: bool,
        list: String,
        current: String,
        log: Vec<String>,
    }

    fn entry(name: &str, secured: &str, known: &str, signal: u8) -> String {
        format!("Hash Index: 0\n\tessid = \"{name}\"\n\tsecured = \"{secured}\"\n\tknown = \"{known}\"\n\tsignal = ({signal})\n\tsupported = \"yes\"\n")
    }

    fn page(service: Service) -> (WifiPage, Rc<RefCell<Service>>, Instant) {
        let s = Rc::new(RefCell::new(service));
        let r = s.clone();
        let sys = System::new(Rc::new(move |_: &str, a: &[&str]| {
            let mut s = r.borrow_mut();
            Ok(match a {
                [.., "scanState"] => if s.scanning { "scanning".into() } else { "idle".into() },
                [.., "scanList"] => s.list.clone(),
                [.., "currentEssid"] => format!("Hash Index: 0\n\tessid = \"{}\"\n\tconnected = \"yes\"\n", s.current),
                [.., "scan", ""] => { s.log.push("scan".into()); String::new() }
                [.., "sh", profile] => { s.log.push(format!("save {profile}")); String::new() }
                [.., what, name] => { s.log.push(format!("{what} {name}")); String::new() }
                _ => String::new(),
            })
        }));
        let now = Instant::now();
        (WifiPage::open(sys, now), s, now)
    }

    fn found() -> (WifiPage, Rc<RefCell<Service>>, Instant) {
        let list = entry("Cafe", "no", "no", 5) + &entry("Home", "yes", "yes", 4) + &entry("Work", "yes", "no", 3) + &entry("Phone", "yes", "yes", 2);
        let (mut p, s, now) = page(Service { scanning: true, list, current: "Home".into(), ..Default::default() });
        assert_eq!(p.poll(now), None);
        s.borrow_mut().scanning = false;
        assert_eq!(p.poll(now), Some(None));
        s.borrow_mut().log.clear();
        (p, s, now)
    }

    fn details(p: &WifiPage) -> Vec<String> {
        (0..p.networks().len()).map(|i| format!("{}: {}", p.networks()[i].name, p.detail(i).unwrap())).collect()
    }

    fn after(now: Instant, s: u64) -> Instant {
        now + Duration::from_secs(s)
    }

    #[test]
    fn the_connected_network_comes_first() {
        assert_eq!(details(&found().0), ["Home: Connected", "Cafe: Open", "Work: Needs a password", "Phone: Saved"]);
    }

    #[test]
    fn it_looks_until_the_radio_is_ready() {
        let (mut p, s, now) = page(Service { scanning: true, ..Default::default() });
        assert_eq!((p.poll(now), p.note()), (None, "Looking for networks…"));
        s.borrow_mut().scanning = false;
        assert_eq!(p.poll(after(now, 2)), None, "nothing found yet: it looks again");
        assert_eq!(s.borrow().log, ["scan", "scan"]);
        assert_eq!((p.poll(after(now, 15)), p.note()), (Some(None), "No networks found"));
        assert_eq!(p.poll(after(now, 16)), None, "then it rests");
    }

    #[test]
    fn an_old_list_is_not_shown_before_the_search_starts() {
        let (mut p, _, now) = page(Service { list: entry("Old", "no", "no", 5), ..Default::default() });
        assert_eq!(p.poll(now), None);
        assert_eq!(p.poll(after(now, 3)), Some(None), "the search was too quick to be seen");
    }

    #[test]
    fn a_saved_network_connects_at_once() {
        let (mut p, s, now) = found();
        assert_eq!(p.select(3, now), Choice::Connecting);
        assert_eq!(s.borrow().log, ["cmConnect Phone"]);
        assert_eq!(p.poll(after(now, 1)), None, "still on the old one");
        assert_eq!(details(&p)[3], "Phone: Connecting…");
        s.borrow_mut().current = "Phone".into();
        assert_eq!(p.poll(after(now, 3)), Some(Some("Connected to Phone".into())));
        assert_eq!(p.select(3, now), Choice::Say("Connected to Phone".into()));
    }

    #[test]
    fn a_wrong_password_is_not_kept() {
        let (mut p, s, now) = found();
        assert_eq!(p.select(2, now), Choice::Password);
        assert_eq!(p.join(2, Some("12345678"), now), Choice::Connecting);
        assert!(s.borrow().log[1].contains("psk = \"12345678\""), "{:?}", s.borrow().log);
        s.borrow_mut().log.clear();
        assert_eq!(p.poll(after(now, 24)), None);
        assert_eq!(p.poll(after(now, 25)), Some(Some("No connection. Is the password right?".into())));
        assert_eq!(s.borrow().log, ["deleteProfile Work"]);
        assert_eq!(p.select(2, now), Choice::Password);
        assert_eq!(p.join(2, Some("right one"), now), Choice::Connecting);
        s.borrow_mut().current = "Work".into();
        assert_eq!(p.poll(after(now, 4)), Some(Some("Connected to Work".into())));
        assert!(p.networks()[2].known);
    }

    #[test]
    fn a_saved_network_that_fails_stays_saved_and_asks() {
        let (mut p, s, now) = found();
        p.select(3, now);
        let said = p.poll(after(now, 25)).unwrap().unwrap();
        assert!(said.contains("Select it again"), "{said}");
        assert_eq!(s.borrow().log, ["cmConnect Phone"], "it may only be out of reach");
        assert_eq!((p.select(3, now), details(&p)[3].as_str()), (Choice::Password, "Phone: Needs a password"));
    }

    #[test]
    fn an_open_network_needs_no_password() {
        let (mut p, s, now) = found();
        assert_eq!(p.select(1, now), Choice::Connecting);
        assert_eq!(s.borrow().log, ["deleteProfile Cafe", "save { essid = \"Cafe\", secured = \"no\" }", "cmConnect Cafe"]);
        assert_eq!(p.poll(after(now, 25)), Some(Some("No connection to Cafe".into())));
    }
}
