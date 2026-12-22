use crate::lipc::{lipc_get_int, lipc_get_str};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WifiState {
    Off,
    On,
    Connected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceStatus {
    pub battery_pct: u8,
    pub charging: bool,
    pub wifi: WifiState,
}

impl DeviceStatus {
    /// Before the first reading.
    pub const UNKNOWN: DeviceStatus = DeviceStatus { battery_pct: 0, charging: false, wifi: WifiState::Off };
}

/// Map `com.lab126.wifid cmState` to a coarse state: CONNECTED, NA (no radio/profile) and
/// anything else (READY, PENDING, ...) meaning radio on but not connected.
pub fn wifi_state_from_cm(cm_state: &str) -> WifiState {
    match cm_state.trim() {
        "CONNECTED" => WifiState::Connected,
        "" | "NA" => WifiState::Off,
        _ => WifiState::On,
    }
}

/// Battery, charging and Wi-Fi now. A value that cannot be read stays as it was in `last`,
/// so one failed question never shows an empty battery.
pub fn read_status(last: &DeviceStatus) -> DeviceStatus {
    let int = |name| lipc_get_int("com.lab126.powerd", name).ok();
    update(last, int("battLevel"), int("isCharging"), lipc_get_str("com.lab126.wifid", "cmState").ok().as_deref())
}

fn update(last: &DeviceStatus, battery: Option<i64>, charging: Option<i64>, cm_state: Option<&str>) -> DeviceStatus {
    DeviceStatus {
        battery_pct: battery.map_or(last.battery_pct, |v| v.clamp(0, 100) as u8),
        charging: charging.map_or(last.charging, |v| v != 0),
        wifi: cm_state.map_or(last.wifi, wifi_state_from_cm),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn wifi_states() {
        assert_eq!(wifi_state_from_cm("CONNECTED"), WifiState::Connected);
        assert_eq!(wifi_state_from_cm("NA"), WifiState::Off);
        assert_eq!(wifi_state_from_cm("READY"), WifiState::On);
    }
    #[test] fn a_failed_reading_keeps_only_that_value() {
        let last = DeviceStatus { battery_pct: 72, charging: true, wifi: WifiState::Connected };
        let now = update(&last, Some(71), Some(0), None);
        assert_eq!(now, DeviceStatus { battery_pct: 71, charging: false, wifi: WifiState::Connected });
        assert_eq!(update(&last, None, None, Some("NA")), DeviceStatus { wifi: WifiState::Off, ..last });
        assert_eq!(update(&last, Some(140), None, None).battery_pct, 100);
    }
}
