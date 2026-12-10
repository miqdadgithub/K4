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

/// Map `com.lab126.wifid cmState` to a coarse state: CONNECTED, NA (no radio/profile) and
/// anything else (READY, PENDING, ...) meaning radio on but not connected.
pub fn wifi_state_from_cm(cm_state: &str) -> WifiState {
    match cm_state.trim() {
        "CONNECTED" => WifiState::Connected,
        "" | "NA" => WifiState::Off,
        _ => WifiState::On,
    }
}

pub fn read_status() -> DeviceStatus {
    let off = DeviceStatus { battery_pct: 0, charging: false, wifi: WifiState::Off };
    let battery = match lipc_get_int("com.lab126.powerd", "battLevel") {
        Ok(v) => v.clamp(0, 100) as u8,
        Err(_) => return off,
    };
    let charging = match lipc_get_int("com.lab126.powerd", "isCharging") {
        Ok(v) => v != 0,
        Err(_) => return off,
    };
    let wifi = match lipc_get_str("com.lab126.wifid", "cmState") {
        Ok(s) => wifi_state_from_cm(&s),
        Err(_) => return off,
    };
    DeviceStatus { battery_pct: battery, charging, wifi }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn wifi_states() {
        assert_eq!(wifi_state_from_cm("CONNECTED"), WifiState::Connected);
        assert_eq!(wifi_state_from_cm("NA"), WifiState::Off);
        assert_eq!(wifi_state_from_cm("READY"), WifiState::On);
    }
}
