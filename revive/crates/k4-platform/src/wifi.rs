//! Wi-Fi networks, through the Kindle's own service (`com.lab126.wifid`).
use crate::lipc::{GET, SET};
use crate::system::System;
use std::io;

const WIFID: &str = "com.lab126.wifid";
const HASH: &str = "/usr/bin/lipc-hash-prop";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Network {
    pub name: String,
    /// Needs a password.
    pub secured: bool,
    /// The Kindle has its password already.
    pub known: bool,
    /// 0 to 5.
    pub signal: u8,
}

impl System {
    /// Starts looking for networks: about a second later `wifi_scanning`, for two or three.
    pub fn wifi_scan(&self) -> io::Result<()> {
        self.run(SET, &["-s", WIFID, "scan", ""]).map(drop)
    }

    pub fn wifi_scanning(&self) -> io::Result<bool> {
        Ok(self.run(GET, &["-s", WIFID, "scanState"])?.trim() == "scanning")
    }

    /// The networks the last search found, the strongest first.
    pub fn wifi_networks(&self) -> io::Result<Vec<Network>> {
        Ok(networks(&self.run(HASH, &["-n", WIFID, "scanList"])?))
    }

    /// The network the Kindle is connected to.
    pub fn wifi_current(&self) -> io::Result<Option<String>> {
        let out = self.run(HASH, &["-n", WIFID, "currentEssid"])?;
        Ok(hashes(&out).into_iter().find(|h| get(h, "connected") == "yes").map(|h| get(&h, "essid").to_string()))
    }

    /// Changes over to a network it knows. If that fails, the service goes back to the last one.
    pub fn wifi_connect(&self, name: &str) -> io::Result<()> {
        self.run(SET, &["-s", WIFID, "cmConnect", name]).map(drop)
    }

    /// Saves a network with its password (`None`: it has none), over an older entry.
    pub fn wifi_save(&self, name: &str, password: Option<&str>) -> io::Result<()> {
        let _ = self.wifi_forget(name);
        let secret = match password {
            // The last value keeps the password out of an Amazon account.
            Some(p) => format!("secured = \"yes\", psk = \"{}\", store_nw_user_pref = (0)", escape(p)),
            None => "secured = \"no\"".into(),
        };
        let profile = format!("{{ essid = \"{}\", {secret} }}", escape(name));
        // The tool reads the entry from its input only.
        self.run("/bin/sh", &["-c", "printf '%s\\n' \"$1\" | /usr/bin/lipc-hash-prop com.lab126.wifid createProfile", "sh", &profile]).map(drop)
    }

    pub fn wifi_forget(&self, name: &str) -> io::Result<()> {
        self.run(SET, &["-s", WIFID, "deleteProfile", name]).map(drop)
    }
}

fn escape(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

type Hash = Vec<(String, String)>;

/// The tool's answer: `Hash Index: 0`, then lines like `essid = "Home"` and `signal = (5)`.
fn hashes(out: &str) -> Vec<Hash> {
    let mut all: Vec<Hash> = Vec::new();
    for line in out.lines() {
        if line.starts_with("Hash Index:") {
            all.push(Vec::new());
        } else if let (Some(hash), Some((key, value))) = (all.last_mut(), line.trim().split_once(" = ")) {
            let value = value.get(1..value.len().saturating_sub(1)).unwrap_or_default();
            hash.push((key.to_string(), value.to_string()));
        }
    }
    all
}

fn get<'a>(hash: &'a Hash, key: &str) -> &'a str {
    hash.iter().find(|(k, _)| k == key).map_or("", |(_, v)| v)
}

fn networks(out: &str) -> Vec<Network> {
    let mut found: Vec<Network> = Vec::new();
    for h in hashes(out) {
        // Hidden networks have no name; the radio cannot use an unsupported one.
        if get(&h, "essid").is_empty() || get(&h, "supported") == "no" {
            continue;
        }
        found.push(Network {
            name: get(&h, "essid").into(),
            secured: get(&h, "secured") == "yes",
            known: get(&h, "known") == "yes",
            signal: get(&h, "signal").parse().unwrap_or(0),
        });
    }
    found.sort_by_key(|n| std::cmp::Reverse(n.signal));
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    const SCAN: &str = "Hash Index: 0\n\tessid = \"Far \"café\" = 2\"\n\tsecured = \"no\"\n\tknown = \"no\"\n\tsignal = (1)\n\tsignal_max = (5)\n\tsupported = \"yes\"\n\twps = \"no\"\n\nHash Index: 1\n\tessid = \"Home\"\n\tsecured = \"yes\"\n\tknown = \"yes\"\n\tsignal = (5)\n\tsupported = \"yes\"\n\nHash Index: 2\n\tessid = \"Office\"\n\tsecured = \"yes\"\n\tsignal = (4)\n\tsupported = \"no\"\n\nHash Index: 3\n\tessid = \"\"\n\tsignal = (4)\n\n";

    #[test]
    fn the_list_is_read_strongest_first() {
        let n = |name: &str, secured, known, signal| Network { name: name.into(), secured, known, signal };
        assert_eq!(networks(SCAN), [n("Home", true, true, 5), n("Far \"café\" = 2", false, false, 1)]);
        assert!(networks("").is_empty());
        assert!(networks("lipc-hash-prop: failed\nHash Index: 0\n\tessid = \"\n").is_empty());
    }

    #[test]
    fn looking_and_the_result() {
        let answer = |state: &'static str| System::new(Rc::new(move |p: &str, _: &[&str]| Ok(if p == GET { state } else { SCAN }.to_string())));
        assert!(answer("scanning\n").wifi_scanning().unwrap());
        assert!(!answer("idle\n").wifi_scanning().unwrap());
        assert_eq!(answer("idle\n").wifi_networks().unwrap().len(), 2);
        assert!(System::unavailable().wifi_networks().is_err());
    }

    #[test]
    fn the_connected_network() {
        let answer = |out: &'static str| System::new(Rc::new(move |_: &str, _: &[&str]| Ok(out.to_string()))).wifi_current().unwrap();
        assert_eq!(answer("Hash Index: 0\n\tessid = \"Home\"\n\tconnected = \"yes\"\n\tsignal = (5)\n"), Some("Home".into()));
        assert_eq!(answer("Hash Index: 0\n\tessid = \"Home\"\n\tconnected = \"no\"\n"), None);
        assert_eq!(answer(""), None);
    }

    #[test]
    fn saving_quotes_what_the_owner_typed() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let l = log.clone();
        let sys = System::new(Rc::new(move |_: &str, a: &[&str]| {
            l.borrow_mut().push(a.last().unwrap().to_string());
            Ok(String::new())
        }));
        sys.wifi_save("My \"net\"", Some("a\\b\"$(c)'")).unwrap();
        sys.wifi_save("Café", None).unwrap();
        assert_eq!(
            *log.borrow(),
            [
                "My \"net\"",
                r#"{ essid = "My \"net\"", secured = "yes", psk = "a\\b\"$(c)'", store_nw_user_pref = (0) }"#,
                "Café",
                r#"{ essid = "Café", secured = "no" }"#,
            ]
        );
    }
}
