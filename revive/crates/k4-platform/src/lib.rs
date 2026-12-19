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
