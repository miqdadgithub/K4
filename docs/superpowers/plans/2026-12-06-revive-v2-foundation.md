# Revive v2 · Plan 1: Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A Rust rewrite of Revive that boots the Kindle 4 straight into the new home screen (top bar + Today page + tab bar) and launches KOReader as the first plugin, keeping every safety behaviour of Revive v1.

**Architecture:** A Cargo workspace with two device binaries (`revive-session` supervisor, `home` UI), one host binary (`revive-preview`, renders screens to PNG), and three library crates: `k4-platform` (framebuffer, e-ink refresh, keys, lipc), `ink-ui` (canvas, text, widgets, refresh policy) and `revive-core` (paths, settings, hand-off, manifests, app/layout traits). Pure logic is unit-tested on the computer; the device parts are verified on the Kindle over SSH.

**Tech Stack:** Rust stable, target `armv7-unknown-linux-musleabihf`, static, linked with `rust-lld` (same as v1: ARMv7-A, VFPv3-D16, hard-float). Crates: `fontdue`, `toml_edit`, `serde`, `serde_json`, `libc`; `png` for the host preview only.

**Spec:** [`docs/superpowers/specs/2026-12-06-revive-v2-design.md`](../specs/2026-12-06-revive-v2-design.md)

**Roadmap (separate plans, each shippable):**
1. **This plan:** foundation, home shell, Today page, Read tab (KOReader plugin), session safety, on-device install.
2. Calendar + Tasks + 5-way keyboard + iCalendar storage (with repeats).
3. Power: wake spike, sleep screen (wallpapers), Open-Meteo weather, clock sync.
4. Books, Settings, More tab with manifest plugins, Continue Reading, KUAL Enable/Disable, MRInstaller package.

## Global Constraints

- Never modify or delete Amazon files. Switching only via `/mnt/us/DONT_START_FRAMEWORK` and the two existing init scripts (`/etc/init.d/revive-boot`, `/etc/init.d/revive-session`, already installed, rc5 `S94` and `S97`), which must keep working **unchanged** with the new binaries.
- `revive-session --boot-check` exits **0** only if Revive is enabled and **Back** (key code 158) is not held; otherwise non-zero.
- "Return to Amazon UI" (hold **Select**) affects **this boot only**: remove `/mnt/us/DONT_START_FRAMEWORK`, run `/etc/init.d/framework start`, exit. Do not touch the enable flag.
- Crash-loop fallback: if `home` exits abnormally 3 times within 120 s, do the same as Return to Amazon UI and log `home kept crashing: removing DONT_START_FRAMEWORK and starting the stock UI`.
- Paths: `/mnt/us/revive` (bin, logs, TZ, apps, data), `/var/local/revive` (`settings.toml`, `ENABLED`), `/tmp/revive` (`session.pid`, `next.json`). When the env var `REVIVE_ROOT` is set, all three become `$REVIVE_ROOT/us`, `$REVIVE_ROOT/var`, `$REVIVE_ROOT/run` (host testing).
- Settings keys keep v1 names: `idle_sleep_mins`, `wake_interval_mins`, `sync_every_n_wakes`, `min_battery_for_wake`, `full_refresh_every`, `long_press_ms`, `text_darkness`, `weather_lat`, `weather_lon`. New in this plan: `home_layout` (only `"today"`), `clock_24h` (default `true`).
- Display: `/dev/fb0`, 600×800, 8 bpp, stride 600, **inverted** (device byte = `255 - grey`, where grey 0 = black, 255 = white). Refresh via `ioctl(fd, 18141 /* FBIO_EINK_UPDATE_DISPLAY_AREA */, &update_area_t{x1,y1,x2,y2,which_fx,buffer=NULL})` with `which_fx` 0 = partial, 1 = full.
- Keys (Linux codes, `/dev/input/event0` keypad and `event1` fiveway): 103 Up, 108 Down, 105 Left, 106 Right, 194 Select (also 28), 158 Back, 102 Home, 139 Menu, 104 Left-page-next, 193 Left-page-prev, 191 Right-page-next, 109 Right-page-prev, 29 Keyboard.
- UI copy: product name **`REVIVE`**; greetings `Good morning` (05–11), `Good afternoon` (12–16), `Good evening` (17–21), `Good night` (22–04); date like `Sunday, 6 December`; 24-hour clock `14:32`.
- Layout (from the approved mockup A): top bar height 44 px with 2 px bottom rule; bottom tab bar height 86 px with 2 px top rule, five tabs `Home · Read · Calendar · Tasks · More`; selected tab/tile = inverted (black fill, white content); cards 2 px border, radius 14, side margin 22 px.
- No full-screen flash on ordinary navigation: full refresh only every `full_refresh_every` partial updates (default 8), on app/tab switch, or on explicit request.
- Fonts: Noto Sans Regular + Bold (SIL OFL 1.1), embedded; licence file shipped next to them.
- Never panic on bad input files: missing/corrupt `settings.toml`, `app.toml`, `next.json` fall back to defaults or are skipped, with a log line.

## Review Focus

1. **Corrupt or partial `settings.toml`** (e.g. power loss mid-write, wrong types) → defaults used, home still starts. Test in Task 3.
2. **Broken plugin folder** (`app.toml` missing fields, `exec` missing) → that app is skipped, others load. Test in Task 4.
3. **Truncated or garbage `next.json`** → treated as "no hand-off", supervisor restarts `home`. Test in Task 4.
4. **Text wider than its box** (long title in top bar or a card) → cut with `…`, never drawn past the box edge. Test in Task 6.
5. **Unset clock** (device time in 1970/2010 after a battery drain) → Today page renders without panic, greeting and date still formatted. Test in Task 8.

---

### Task 1: Workspace, toolchain and a "hello" binary running on the Kindle

**Files:**
- Create: `revive/Cargo.toml` (workspace), `revive/rust-toolchain.toml`, `revive/.cargo/config.toml`
- Create: `revive/apps/home/Cargo.toml`, `revive/apps/home/src/main.rs`
- Create: `revive/apps/session/Cargo.toml`, `revive/apps/session/src/main.rs`
- Create: `revive/crates/{k4-platform,ink-ui,revive-core}/Cargo.toml` + `src/lib.rs`
- Create: `tools/deploy.sh`
- Modify: `.gitignore` (add `revive/target/`)

**Interfaces:**
- Produces: binaries `home` and `revive-session` (package names `revive-home`, `revive-session`, `[[bin]] name` as given), `tools/deploy.sh <kindle-ip> [--bin NAME]`.

- [ ] **Step 1: Toolchain.** `mise use -g rust@stable` (or rustup), then `rustup target add armv7-unknown-linux-musleabihf`. `.cargo/config.toml`:

```toml
[target.armv7-unknown-linux-musleabihf]
linker = "rust-lld"
rustflags = ["-C", "target-feature=+crt-static", "-C", "target-cpu=cortex-a8"]
```

`[profile.release]` in the workspace: `opt-level = "s"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true`.

- [ ] **Step 2:** `home` and `revive-session` mains print `revive v2 <bin> <CARGO_PKG_VERSION>` and exit 0.

- [ ] **Step 3: Verify the cross build.**
Run: `cd revive && cargo build --release --target armv7-unknown-linux-musleabihf && file target/armv7-unknown-linux-musleabihf/release/home`
Expected: `ELF 32-bit LSB executable, ARM, EABI5 … statically linked`.

- [ ] **Step 4: `tools/deploy.sh`.** It must: build release for the target; `ssh root@IP` with `-i ~/.ssh/kindle_k4_ed25519`; run `lipc-set-prop com.lab126.powerd preventScreenSaver 1` (keeps Wi-Fi up during development); on first run copy the existing `/mnt/us/revive/bin/{home,revive-session}` to `/mnt/us/revive/bin-v1/` if that folder doesn't exist; copy the new binaries to `/mnt/us/revive/bin/` via a temp name + `mv`; `chmod +x`.

- [ ] **Step 5: Verify on the device.**
Run: `tools/deploy.sh <ip> && ssh … /mnt/us/revive/bin/home`
Expected: prints `revive v2 home 0.1.0`; `/mnt/us/revive/bin-v1/home` exists.

- [ ] **Step 6: Commit** `feat(revive): workspace, armv7 musl toolchain, deploy script`.

---

### Task 2: `k4-platform`: frame, keys, input events, framebuffer, lipc

**Files:**
- Create: `revive/crates/k4-platform/src/{geom.rs,frame.rs,keys.rs,input.rs,einkfb.rs,lipc.rs,status.rs}`
- Test: inline `#[cfg(test)]` modules in each file.

**Interfaces:**
- Produces:
  - `pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }` with `fn union(self, other: Rect) -> Rect`, `fn intersect(self, other: Rect) -> Option<Rect>`, `fn area(self) -> i64`.
  - `pub struct GrayFrame { pub width: u32, pub height: u32, pub pixels: Vec<u8> }` (0 = black, 255 = white), `fn new(w, h, fill: u8)`, `fn get(&self, x, y) -> u8`, `fn set(&mut self, x, y, v: u8)`.
  - `pub enum Key { Up, Down, Left, Right, Select, Back, Home, Menu, LeftNext, LeftPrev, RightNext, RightPrev, Keyboard, Other(u16) }`, `pub fn key_from_code(code: u16) -> Key`.
  - `pub enum KeyAction { Press, Release, Repeat }`, `pub struct KeyEvent { pub key: Key, pub action: KeyAction, pub time_ms: u64 }`, `pub fn parse_input_event(raw: &[u8; 16]) -> Option<KeyEvent>` (32-bit `struct input_event`: `tv_sec i32, tv_usec i32, type u16, code u16, value i32`; only `type == 1`; value 1 Press, 0 Release, 2 Repeat).
  - `pub struct InputReader` with `fn open(paths: &[&str]) -> io::Result<Self>`, `fn poll(&mut self, timeout_ms: i32) -> io::Result<Vec<KeyEvent>>`, `fn key_held(&self, code: u16) -> io::Result<bool>` (EVIOCGKEY).
  - `pub fn key_bit_set(bitmap: &[u8], code: u16) -> bool`.
  - `pub enum Refresh { Partial, Full }`, `pub trait Display { fn size(&self) -> (u32, u32); fn present(&mut self, frame: &GrayFrame, rect: Rect, mode: Refresh) -> io::Result<()>; }`.
  - `pub struct EinkFb` implements `Display` (`fn open("/dev/fb0") -> io::Result<Self>`).
  - `pub fn to_device_byte(grey: u8) -> u8` (= `255 - grey`).
  - `pub fn lipc_get_int(service: &str, prop: &str) -> io::Result<i64>`, `pub fn lipc_get_str(service: &str, prop: &str) -> io::Result<String>`, `pub fn lipc_set_int(service: &str, prop: &str, v: i64) -> io::Result<()>` (spawn `/usr/bin/lipc-get-prop -i|-s` and `lipc-set-prop -i`), `pub fn parse_lipc_int(out: &str) -> Option<i64>`.
  - `pub enum WifiState { Off, On, Connected }`, `pub fn wifi_state_from_cm(cm_state: &str) -> WifiState`, `pub struct DeviceStatus { pub battery_pct: u8, pub charging: bool, pub wifi: WifiState }`, `pub fn read_status() -> DeviceStatus` (any lipc error → `battery_pct: 0, charging: false, wifi: Off`).

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn maps_k4_keys() {
    assert_eq!(key_from_code(103), Key::Up);
    assert_eq!(key_from_code(194), Key::Select);
    assert_eq!(key_from_code(28), Key::Select);
    assert_eq!(key_from_code(158), Key::Back);
    assert_eq!(key_from_code(191), Key::RightNext);
    assert_eq!(key_from_code(999), Key::Other(999));
}
#[test] fn parses_key_press_event() {
    let mut raw = [0u8; 16];
    raw[0..4].copy_from_slice(&5i32.to_le_bytes());       // tv_sec
    raw[4..8].copy_from_slice(&250_000i32.to_le_bytes()); // tv_usec
    raw[8..10].copy_from_slice(&1u16.to_le_bytes());      // EV_KEY
    raw[10..12].copy_from_slice(&158u16.to_le_bytes());
    raw[12..16].copy_from_slice(&1i32.to_le_bytes());
    let ev = parse_input_event(&raw).unwrap();
    assert_eq!((ev.key, ev.action, ev.time_ms), (Key::Back, KeyAction::Press, 5250));
}
#[test] fn ignores_non_key_events() { let mut raw = [0u8; 16]; raw[8] = 0; assert!(parse_input_event(&raw).is_none()); }
#[test] fn key_bitmap() { let mut b = [0u8; 64]; b[158 / 8] = 1 << (158 % 8); assert!(key_bit_set(&b, 158)); assert!(!key_bit_set(&b, 157)); }
#[test] fn device_bytes_are_inverted() { assert_eq!(to_device_byte(0), 255); assert_eq!(to_device_byte(255), 0); }
#[test] fn wifi_states() {
    assert_eq!(wifi_state_from_cm("CONNECTED"), WifiState::Connected);
    assert_eq!(wifi_state_from_cm("NA"), WifiState::Off);
    assert_eq!(wifi_state_from_cm("READY"), WifiState::On);
}
#[test] fn lipc_int_output() { assert_eq!(parse_lipc_int("87\n"), Some(87)); assert_eq!(parse_lipc_int("oops"), None); }
#[test] fn rect_union_and_intersect() {
    let a = Rect { x: 0, y: 0, w: 10, h: 10 }; let b = Rect { x: 5, y: 5, w: 10, h: 10 };
    assert_eq!(a.union(b), Rect { x: 0, y: 0, w: 15, h: 15 });
    assert_eq!(a.intersect(b), Some(Rect { x: 5, y: 5, w: 5, h: 5 }));
}
```

- [ ] **Step 2:** Run `cargo test -p k4-platform`. Expected: FAIL (items not defined).

- [ ] **Step 3: Implement** the interfaces above. `EinkFb::present`: for each row in `rect`, write `to_device_byte` bytes at offset `y * stride + x` (use `pwrite` on the fd; stride from `FBIOGET_FSCREENINFO`, size from `FBIOGET_VSCREENINFO`), then the update ioctl with `which_fx` 0/1. `InputReader::poll` uses `libc::poll` over non-blocking fds and reads 16-byte records. `key_held` uses `EVIOCGKEY(64)` = `_IOC(_IOC_READ, 'E', 0x18, 64)`.

- [ ] **Step 4:** Run `cargo test -p k4-platform`. Expected: all PASS.

- [ ] **Step 5: On-device smoke test.** Add a temporary `--selftest` flag to `home`: fill the screen white, draw a black 200×200 square at (200,300), `present(Full)`, then print every key event for 10 s.
Run: deploy, then `ssh … /mnt/us/revive/bin/home --selftest` while pressing Up, Select, Back, and right-page-next.
Expected: black square on white (proves the inversion), and the console lists `Up Press … Select Press … Back Press … RightNext Press`.

- [ ] **Step 6: Commit** `feat(k4-platform): frame, keys, input, einkfb display, lipc status`.

---

### Task 3: `revive-core`: paths, settings, atomic writes

**Files:**
- Create: `revive/crates/revive-core/src/{paths.rs,settings.rs,fsutil.rs}`

**Interfaces:**
- Produces:
  - `pub struct Paths { pub us: PathBuf, pub var: PathBuf, pub run: PathBuf }`, `impl Paths { pub fn from_env() -> Self; pub fn settings(&self) -> PathBuf; pub fn enabled_flag(&self) -> PathBuf; pub fn pid_file(&self) -> PathBuf; pub fn handoff(&self) -> PathBuf; pub fn apps_dir(&self) -> PathBuf; pub fn log_file(&self) -> PathBuf; pub fn tz_file(&self) -> PathBuf; pub fn dont_start_framework(&self) -> PathBuf }`. Defaults are as in Global Constraints. `dont_start_framework` = `/mnt/us/DONT_START_FRAMEWORK`, or `$REVIVE_ROOT/us/../DONT_START_FRAMEWORK` (i.e. `$REVIVE_ROOT/DONT_START_FRAMEWORK`) when overridden.
  - `pub struct Settings { pub idle_sleep_mins: u32, pub wake_interval_mins: u32, pub sync_every_n_wakes: u32, pub min_battery_for_wake: u8, pub full_refresh_every: u32, pub long_press_ms: u32, pub text_darkness: u8, pub weather_lat: Option<f64>, pub weather_lon: Option<f64>, pub home_layout: HomeLayoutKind, pub clock_24h: bool }`, `impl Default` with **10, 60, 1, 15, 8, 800, 6, None, None, Today, true**; `pub fn load_settings(path: &Path) -> Settings` (missing file, parse error or wrong-typed key → that key's default, log a warning); `pub fn save_settings(path: &Path, s: &Settings) -> io::Result<()>` (preserves unknown keys and comments via `toml_edit`).
  - `pub enum HomeLayoutKind { Today }` (string `"today"`; unknown → `Today`).
  - `pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()>` (write `path.tmp`, `fsync`, `rename`).

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn defaults_when_missing() { let s = load_settings(Path::new("/nonexistent/settings.toml")); assert_eq!(s.full_refresh_every, 8); assert_eq!(s.long_press_ms, 800); assert!(s.clock_24h); }
#[test] fn reads_v1_keys() { /* file: "full_refresh_every = 5\nweather_lat = 45.07\n" */ let s = load_from_str(..); assert_eq!(s.full_refresh_every, 5); assert_eq!(s.weather_lat, Some(45.07)); }
#[test] fn corrupt_file_gives_defaults() { /* file: "full_refresh_every = \"abc\"\n[[[ garbage" */ let s = ..; assert_eq!(s.full_refresh_every, 8); }
#[test] fn wrong_type_only_affects_that_key() { /* "long_press_ms = \"x\"\ntext_darkness = 3\n" */ assert_eq!((s.long_press_ms, s.text_darkness), (800, 3)); }
#[test] fn save_keeps_unknown_keys() { /* existing "# note\nfoo = 1\n", save defaults, reread text */ assert!(text.contains("foo = 1")); assert!(text.contains("# note")); }
#[test] fn revive_root_override() { /* REVIVE_ROOT=/tmp/x */ assert_eq!(p.settings(), PathBuf::from("/tmp/x/var/settings.toml")); assert_eq!(p.handoff(), PathBuf::from("/tmp/x/run/next.json")); }
#[test] fn atomic_write_leaves_no_tmp() { write_atomic(&f, b"hi").unwrap(); assert_eq!(fs::read(&f).unwrap(), b"hi"); assert!(!f.with_extension("tmp").exists()); }
```

(`load_from_str` is a test helper that writes to a temp dir and calls `load_settings`.)

- [ ] **Step 2:** `cargo test -p revive-core`. Expected: FAIL.
- [ ] **Step 3: Implement.**
- [ ] **Step 4:** `cargo test -p revive-core`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(revive-core): paths, settings with v1 keys, atomic writes`.

---

### Task 4: `revive-core`: hand-off and plugin manifests

**Files:**
- Create: `revive/crates/revive-core/src/{handoff.rs,manifest.rs}`
- Create: `revive/plugins/koreader/app.toml` (installed to `/mnt/us/revive/apps/koreader/app.toml`)

**Interfaces:**
- Consumes: `Paths`, `write_atomic` (Task 3).
- Produces:
  - `#[derive(Serialize, Deserialize, PartialEq, Debug)] #[serde(tag = "kind")] pub enum Handoff { Launch { app_id: String }, LaunchExternal { program: String, args: Vec<String>, handles_power: bool }, ReturnToStock }`.
  - `pub fn write_handoff(path: &Path, h: &Handoff) -> io::Result<()>` (atomic JSON), `pub fn take_handoff(path: &Path) -> Option<Handoff>` (read, delete, `None` if missing or unparsable; unparsable → log).
  - `pub enum Placement { Tab, More }` (`"tab"`/`"more"`, default `More`), `pub struct AppManifest { pub id: String, pub name: String, pub exec: PathBuf /* absolute after resolve */, pub args: Vec<String>, pub icon: Option<PathBuf>, pub placement: Placement, pub handles_power: bool /* default false */ }`.
  - `pub fn parse_manifest(dir: &Path, text: &str) -> Result<AppManifest, String>` (`id`, `name`, `exec` required; relative `exec`/`icon` resolved against `dir`).
  - `pub fn scan_apps(apps_dir: &Path) -> Vec<AppManifest>`: every `<dir>/app.toml`; skip (log) if parse fails or `exec` doesn't exist; sorted by `name`; duplicate `id` → keep first.

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn handoff_roundtrip() { write_handoff(&p, &Handoff::ReturnToStock).unwrap(); assert_eq!(take_handoff(&p), Some(Handoff::ReturnToStock)); assert!(!p.exists()); }
#[test] fn launch_external_json_shape() { let j = serde_json::to_string(&Handoff::LaunchExternal{program:"/a".into(), args:vec![], handles_power:true}).unwrap(); assert!(j.contains("\"kind\":\"LaunchExternal\"")); }
#[test] fn garbage_handoff_is_none() { fs::write(&p, b"{\"kind\":\"Lau").unwrap(); assert_eq!(take_handoff(&p), None); assert!(!p.exists()); }
#[test] fn manifest_resolves_relative_exec() { let m = parse_manifest(Path::new("/mnt/us/revive/apps/x"), "id=\"x\"\nname=\"X\"\nexec=\"run.sh\"\n").unwrap(); assert_eq!(m.exec, PathBuf::from("/mnt/us/revive/apps/x/run.sh")); assert_eq!(m.placement, Placement::More); assert!(!m.handles_power); }
#[test] fn manifest_missing_exec_is_error() { assert!(parse_manifest(dir, "id=\"x\"\nname=\"X\"\n").is_err()); }
#[test] fn scan_skips_broken_and_missing_exec() { /* apps/good (exec exists), apps/broken (bad toml), apps/ghost (exec missing) */ let v = scan_apps(&apps); assert_eq!(v.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), vec!["good"]); }
```

- [ ] **Step 2:** `cargo test -p revive-core`. Expected: FAIL.
- [ ] **Step 3: Implement.** KOReader manifest file:

```toml
id = "koreader"
name = "Read"
exec = "/mnt/us/koreader/koreader.sh"
placement = "tab"
handles_power = true
```

- [ ] **Step 4:** `cargo test -p revive-core`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(revive-core): hand-off file and app.toml plugin manifests`.

---

### Task 5: `ink-ui`: canvas, refresh policy, host PNG output

**Files:**
- Create: `revive/crates/ink-ui/src/{canvas.rs,refresh.rs,png_out.rs}` (`png_out` behind feature `host`)

**Interfaces:**
- Consumes: `GrayFrame`, `Rect`, `Refresh` (Task 2).
- Produces:
  - `pub struct Canvas { pub frame: GrayFrame, dirty: Option<Rect> }`, `fn new(w, h) -> Self` (white), `fn fill_rect(&mut self, r: Rect, grey: u8)`, `fn stroke_rect(&mut self, r: Rect, width: i32, grey: u8)`, `fn rounded_rect(&mut self, r: Rect, radius: i32, fill: Option<u8>, stroke: Option<(i32, u8)>)`, `fn hline(&mut self, x: i32, y: i32, w: i32, width: i32, grey: u8)`, `fn take_dirty(&mut self) -> Option<Rect>`. All drawing clips to the frame and marks the dirty area.
  - `pub struct RefreshPolicy { full_every: u32, partials: u32 }`, `fn new(full_every: u32) -> Self`, `fn decide(&mut self, force_full: bool) -> Refresh`.
  - (feature `host`) `pub fn save_png(frame: &GrayFrame, path: &Path) -> io::Result<()>`.

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn fill_clips_and_marks_dirty() { let mut c = Canvas::new(600, 800); c.fill_rect(Rect{x:590,y:790,w:50,h:50}, 0); assert_eq!(c.frame.get(599, 799), 0); assert_eq!(c.take_dirty(), Some(Rect{x:590,y:790,w:10,h:10})); assert_eq!(c.take_dirty(), None); }
#[test] fn rounded_corner_is_not_filled() { let mut c = Canvas::new(100, 100); c.rounded_rect(Rect{x:0,y:0,w:100,h:100}, 14, Some(0), None); assert_eq!(c.frame.get(0, 0), 255); assert_eq!(c.frame.get(50, 50), 0); }
#[test] fn full_refresh_every_n() { let mut p = RefreshPolicy::new(3); assert_eq!(p.decide(false), Refresh::Partial); assert_eq!(p.decide(false), Refresh::Partial); assert_eq!(p.decide(false), Refresh::Full); assert_eq!(p.decide(false), Refresh::Partial); }
#[test] fn forced_full_resets_counter() { let mut p = RefreshPolicy::new(3); p.decide(false); assert_eq!(p.decide(true), Refresh::Full); assert_eq!(p.decide(false), Refresh::Partial); }
#[test] fn zero_means_never_auto_full() { let mut p = RefreshPolicy::new(0); for _ in 0..50 { assert_eq!(p.decide(false), Refresh::Partial); } }
```

- [ ] **Step 2:** `cargo test -p ink-ui`. Expected: FAIL.
- [ ] **Step 3: Implement.** Anti-alias rounded corners by coverage (4×4 supersampling per corner pixel) so curves look smooth on e-ink.
- [ ] **Step 4:** `cargo test -p ink-ui --features host`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(ink-ui): canvas, refresh policy, host PNG output`.

---

### Task 6: `ink-ui`: fonts and text

**Files:**
- Create: `revive/crates/ink-ui/fonts/NotoSans-Regular.ttf`, `NotoSans-Bold.ttf`, `OFL.txt`
- Create: `revive/crates/ink-ui/src/text.rs`

**Interfaces:**
- Consumes: `Canvas` (Task 5).
- Produces:
  - `pub enum Weight { Regular, Bold }`, `pub struct Fonts { .. }`, `fn Fonts::embedded() -> Fonts` (`include_bytes!`).
  - `pub struct TextStyle { pub weight: Weight, pub size: f32, pub grey: u8 }`.
  - `fn Fonts::measure(&self, style: &TextStyle, text: &str) -> i32` (advance width, px).
  - `fn Fonts::draw(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, text: &str, darkness: u8) -> i32` (returns the width drawn).
  - `fn Fonts::draw_fit(&self, canvas: &mut Canvas, style: &TextStyle, x: i32, baseline: i32, max_w: i32, text: &str, darkness: u8) -> i32` (cuts with `…` so the result fits `max_w`).
  - `pub fn coverage_to_grey(coverage: u8, ink: u8, darkness: u8) -> u8`: blend between white (255) and `ink`, with coverage gamma `g = 1.0 + (5 - darkness) as f32 * 0.12` (darkness 0..=10, default 6 → slightly darker than linear); clamp.

- [ ] **Step 1: Fonts.** Download Noto Sans Regular and Bold TTF (hinted, static) from the official `notofonts/latin-greek-cyrillic` GitHub release, plus its `OFL.txt`. Record the source URL and SHA-256 in `crates/ink-ui/fonts/SOURCES.txt`.

- [ ] **Step 2: Write failing tests.**

```rust
#[test] fn measure_grows_with_text() { let f = Fonts::embedded(); let s = TextStyle{weight:Weight::Regular,size:20.0,grey:0}; assert!(f.measure(&s, "REVIVE") > f.measure(&s, "REV")); }
#[test] fn bold_is_wider() { /* same text/size */ assert!(f.measure(&bold, "Calendar") > f.measure(&reg, "Calendar")); }
#[test] fn draw_fit_never_exceeds_box() { let mut c = Canvas::new(600, 100); let w = f.draw_fit(&mut c, &s, 10, 50, 120, "A very long event title that cannot fit", 6); assert!(w <= 120); for y in 0..100 { for x in 131..600 { assert_eq!(c.frame.get(x, y), 255); } } }
#[test] fn draw_fit_keeps_short_text_whole() { let full = f.measure(&s, "Tasks"); assert_eq!(f.draw_fit(&mut c, &s, 0, 50, 300, "Tasks", 6), full); }
#[test] fn darkness_increases_ink() { assert!(coverage_to_grey(128, 0, 8) < coverage_to_grey(128, 0, 2)); assert_eq!(coverage_to_grey(255, 0, 6), 0); assert_eq!(coverage_to_grey(0, 0, 6), 255); }
```

- [ ] **Step 3:** `cargo test -p ink-ui`. Expected: FAIL.
- [ ] **Step 4: Implement** with `fontdue` (rasterize per glyph, cache glyphs by `(char, weight, size)` in a `HashMap`, kerning from `fontdue` horizontal kern pairs).
- [ ] **Step 5:** `cargo test -p ink-ui --features host`. Expected: PASS.
- [ ] **Step 6: Commit** `feat(ink-ui): embedded Noto Sans, text drawing, fit with ellipsis, darkness`.

---

### Task 7: `ink-ui` widgets + `revive-preview` host tool

**Files:**
- Create: `revive/crates/ink-ui/src/widgets/{mod.rs,top_bar.rs,tab_bar.rs,card.rs,icons.rs}`
- Create: `revive/apps/preview/Cargo.toml`, `revive/apps/preview/src/main.rs` (host-only binary `revive-preview`)
- Create: `revive/crates/ink-ui/tests/golden/` (reference PNGs committed after review)

**Interfaces:**
- Consumes: `Canvas`, `Fonts`, `TextStyle` (Tasks 5–6); `WifiState` (Task 2).
- Produces:
  - `pub const SCREEN_W: i32 = 600; pub const SCREEN_H: i32 = 800; pub const TOP_BAR_H: i32 = 44; pub const TAB_BAR_H: i32 = 86; pub const MARGIN: i32 = 22;`
  - `pub struct TopBarModel { pub title: String, pub time: String, pub weather: Option<String>, pub wifi: WifiState, pub battery_pct: u8, pub charging: bool }`, `pub fn draw_top_bar(c: &mut Canvas, f: &Fonts, m: &TopBarModel, darkness: u8) -> Rect`, `pub fn top_bar_title_max_x(f: &Fonts, m: &TopBarModel) -> i32` (rightmost x the title may use: status cluster's left edge minus 16 px).
  - `pub enum Icon { Home, Read, Calendar, Tasks, More, Wifi, WifiOff, Battery, Charging, Cloud }`, `pub fn draw_icon(c: &mut Canvas, icon: Icon, r: Rect, grey: u8)` (simple vector shapes drawn with canvas primitives; greyscale only).
  - `pub struct TabItem { pub label: String, pub icon: Icon }`, `pub fn draw_tab_bar(c: &mut Canvas, f: &Fonts, tabs: &[TabItem], selected: usize, darkness: u8) -> Rect` (selected tab inverted).
  - `pub fn draw_card(c: &mut Canvas, r: Rect) -> Rect` (2 px border, radius 14; returns the inner content rect with 16/20 px padding).
  - `revive-preview --screen <name> --out <file.png>` where `name` ∈ `topbar`, `tabbar`, `today` (`today` added in Task 8).

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn top_bar_has_rule_at_bottom() { let mut c = Canvas::new(600, 800); let r = draw_top_bar(&mut c, &f, &model("14:32"), 6); assert_eq!(r, Rect{x:0,y:0,w:600,h:44}); assert_eq!(c.frame.get(300, 43), 0); assert_eq!(c.frame.get(300, 44), 255); }
#[test] fn selected_tab_is_inverted() { let mut c = Canvas::new(600, 800); draw_tab_bar(&mut c, &f, &tabs5(), 0, 6); assert_eq!(c.frame.get(5, 800 - 5), 0); assert_eq!(c.frame.get(600 - 5, 800 - 5), 255); }
#[test] fn long_title_does_not_hit_status_icons() { /* title "REVIVE REVIVE REVIVE REVIVE REVIVE REVIVE" */ let mut c = ..; draw_top_bar(..); let x = top_bar_title_max_x(&f, &m); for y in 4..40 { for xx in x + 1..x + 16 { assert_eq!(c.frame.get(xx as u32, y), 255); } } }
#[test] fn card_inner_rect() { assert_eq!(draw_card(&mut c, Rect{x:22,y:100,w:556,h:200}), Rect{x:42,y:116,w:516,h:168}); }
```

- [ ] **Step 2:** `cargo test -p ink-ui`. Expected: FAIL.
- [ ] **Step 3: Implement** the widgets to match mockup A (status cluster right-aligned: weather · time · Wi-Fi icon · battery outline with fill proportional to `battery_pct`, lightning glyph when charging).
- [ ] **Step 4:** `cargo test -p ink-ui`. Expected: PASS.
- [ ] **Step 5: Visual check.** Run `cargo run -p revive-preview -- --screen topbar --out /tmp/topbar.png` and `--screen tabbar`. Open both PNGs next to the approved mockup A. Expected: same arrangement; crisp text; no clipped glyphs. Copy approved images to `tests/golden/`.
- [ ] **Step 6: Commit** `feat(ink-ui): top bar, tab bar, card, icons; revive-preview tool`.

---

### Task 8: `revive-core` app/layout traits + Today page + home shell

**Files:**
- Create: `revive/crates/revive-core/src/{app.rs,layout.rs,clock.rs}`
- Create: `revive/apps/home/src/{main.rs,today.rs,placeholder.rs,more.rs,shell.rs}`

**Interfaces:**
- Consumes: everything above.
- Produces:
  - `pub enum Gesture { Tap(Key), Hold(Key) }`, `pub struct GestureTracker { long_press_ms: u32, .. }`, `fn feed(&mut self, ev: &KeyEvent) -> Option<Gesture>` (Press stores the time; Release before `long_press_ms` → `Tap`; a Repeat or Release at/after `long_press_ms` → one `Hold`, then nothing until the next Press).
  - `pub enum AppAction { None, Redraw, Handoff(Handoff) }`.
  - `pub trait App { fn id(&self) -> &str; fn title(&self) -> &str; fn render(&mut self, cx: &mut RenderCx, area: Rect); fn on_gesture(&mut self, g: Gesture) -> AppAction; }`, `pub struct RenderCx<'a> { pub canvas: &'a mut Canvas, pub fonts: &'a Fonts, pub settings: &'a Settings, pub now: LocalTime, pub status: &'a DeviceStatus }`.
  - `pub trait HomeLayout { fn render(&mut self, cx: &mut RenderCx, apps: &mut [Box<dyn App>], selected_tab: usize); fn on_gesture(&mut self, g: Gesture, apps: &mut [Box<dyn App>], selected_tab: &mut usize) -> AppAction; }`, `pub struct TodayTabsLayout` (focus model: **Left/Right** move between tabs; **Down/Up** move focus into/out of the current app's content; **Select** activates; Home returns to the Home tab).
  - `pub struct LocalTime { pub year: i32, pub month: u32, pub day: u32, pub weekday: u32 /* 0 = Sunday */, pub hour: u32, pub minute: u32 }`, `pub fn local_now() -> LocalTime` (sets `TZ` env from `Paths::tz_file()` once, then `libc::localtime_r`), `pub fn greeting(hour: u32) -> &'static str`, `pub fn format_date(t: &LocalTime) -> String` (`"Sunday, 6 December"`), `pub fn format_time(t: &LocalTime, h24: bool) -> String` (`"14:32"` / `"2:32 PM"`).
  - Home tabs, in order: `Home` (Today app), `Read` (KOReader manifest → `Handoff::LaunchExternal`; if no `koreader` manifest/exec → message `KOReader is not installed` + install hint), `Calendar` and `Tasks` (placeholder app: title + `Coming in the next update`), `More` (list: plugins with `placement = more`, then `Return to Amazon UI`, which asks `Hold Select to return to the Amazon UI`; `Hold(Select)` → `Handoff::ReturnToStock`).
  - Today app content (this plan): big clock (64 px bold), date (24 px), greeting line (19 px, grey 85), weather `—` until Plan 3, TODAY card with `Nothing planned today` until Plan 2.

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn greetings() { assert_eq!(greeting(5), "Good morning"); assert_eq!(greeting(12), "Good afternoon"); assert_eq!(greeting(17), "Good evening"); assert_eq!(greeting(22), "Good night"); assert_eq!(greeting(3), "Good night"); }
#[test] fn date_and_time_format() { let t = LocalTime{year:2026,month:12,day:6,weekday:0,hour:14,minute:32}; assert_eq!(format_date(&t), "Sunday, 6 December"); assert_eq!(format_time(&t,true), "14:32"); assert_eq!(format_time(&t,false), "2:32 PM"); }
#[test] fn unset_clock_still_formats() { let t = LocalTime{year:1970,month:1,day:1,weekday:4,hour:0,minute:0}; assert_eq!(format_date(&t), "Thursday, 1 January"); }
#[test] fn tap_vs_hold() { let mut g = GestureTracker::new(800); assert_eq!(g.feed(&press(Key::Select, 0)), None); assert_eq!(g.feed(&release(Key::Select, 200)), Some(Gesture::Tap(Key::Select))); g.feed(&press(Key::Select, 1000)); assert_eq!(g.feed(&repeat(Key::Select, 1900)), Some(Gesture::Hold(Key::Select))); assert_eq!(g.feed(&release(Key::Select, 2000)), None); }
#[test] fn tabs_wrap_and_home_resets() { /* layout with 5 tabs */ l.on_gesture(Gesture::Tap(Key::Left), &mut apps, &mut sel); assert_eq!(sel, 4); l.on_gesture(Gesture::Tap(Key::Home), &mut apps, &mut sel); assert_eq!(sel, 0); }
#[test] fn hold_select_in_more_returns_to_stock() { /* sel = More, focus on "Return to Amazon UI" */ assert!(matches!(more.on_gesture(Gesture::Hold(Key::Select)), AppAction::Handoff(Handoff::ReturnToStock))); }
#[test] fn read_tab_without_koreader_shows_message() { /* no manifests */ let mut read = ReadApp::new(None); assert!(matches!(read.on_gesture(Gesture::Tap(Key::Select)), AppAction::Redraw)); /* render to canvas and assert message string was drawn: ReadApp exposes last_message() for tests */ assert_eq!(read.last_message(), Some("KOReader is not installed")); }
```

- [ ] **Step 2:** `cargo test --workspace`. Expected: FAIL.
- [ ] **Step 3: Implement** the traits, Today, placeholder, More and Read apps, `TodayTabsLayout`, and the home main loop: load `Settings`, `Paths`, `Fonts`; `scan_apps`; open `EinkFb` + `InputReader(["/dev/input/event0","/dev/input/event1"])`; render the full screen with `Refresh::Full`; loop `poll(1000)`: feed gestures, redraw only the dirty rect via `RefreshPolicy`; redraw the clock when the minute changes; refresh `read_status()` every 60 s. On `AppAction::Handoff(h)`: `write_handoff(paths.handoff(), &h)` and exit 0. Add `--screen today` to `revive-preview` (fixed time 14:32, Sunday 6 December, battery 72 %, Wi-Fi connected).
- [ ] **Step 4:** `cargo test --workspace`. Expected: PASS.
- [ ] **Step 5: Visual check.** `cargo run -p revive-preview -- --screen today --out /tmp/today.png`. Expected: matches mockup A's structure (top bar, big clock, date, greeting, TODAY card, tab bar with Home selected).
- [ ] **Step 6: On-device check.** Deploy, then over SSH: `/etc/init.d/framework stop; /mnt/us/revive/bin/home`. Expected: the Today page appears; Left/Right move the black tab highlight with partial refreshes only (no flash); every 8th update is a full refresh; Read → KOReader starts (home exits, `cat /tmp/revive/next.json` shows `LaunchExternal`). Afterwards: `/etc/init.d/framework start`.
- [ ] **Step 7: Commit** `feat(home): app and layout traits, Today page, tabs, Read via KOReader plugin`.

---

### Task 9: `revive-session`: boot check, supervisor, crash fallback, hand-offs

**Files:**
- Create: `revive/apps/session/src/{main.rs,bootcheck.rs,supervisor.rs,stock.rs,log.rs}`

**Interfaces:**
- Consumes: `Paths`, `Handoff`, `take_handoff`, `InputReader::key_held` (Tasks 2–4).
- Produces:
  - `pub enum BootChoice { Revive, Stock }`, `pub fn boot_decision(enabled: bool, back_held: bool) -> BootChoice`.
  - `pub enum Verdict { Restart, GiveUp }`, `pub struct CrashTracker { window_s: u64 /* 120 */, max: usize /* 3 */, exits: VecDeque<u64> }`, `fn record(&mut self, now_s: u64, clean: bool) -> Verdict` (clean exits clear the history).
  - `pub fn return_to_stock(paths: &Paths, reason: &str)`: log `reason`, remove `dont_start_framework()`, spawn `/etc/init.d/framework start`, remove the pid file, exit 0.
  - `pub struct Logger` writing `<unix time> <message>` lines to `Paths::log_file()` (`/mnt/us/revive/logs/session.log`), rotating to `session.log.1` above 64 KiB.
  - CLI: `revive-session --boot-check` (exit code per `boot_decision`; 0 = Revive), `revive-session` (supervise).
  - Supervisor loop: refuse to run if `session.pid` names a live process (log `another session is already running`, exit 1); write pid; `mkdir -p` run dir; loop: spawn `us/bin/home`, wait; then `take_handoff()`:
    - `Some(LaunchExternal{program,args,..})` → run it, wait, loop (a non-zero exit of an external app is **not** a home crash);
    - `Some(ReturnToStock)` → `return_to_stock(.., "user chose Return to Amazon UI (this boot only)")`;
    - `Some(Launch{..})` → loop (reserved for Plan 4);
    - `None` → `CrashTracker::record(now, status.success())`; `GiveUp` → `return_to_stock(.., "home kept crashing: removing DONT_START_FRAMEWORK and starting the stock UI")`; otherwise sleep 1 s and loop.
  - On SIGTERM (from `/etc/init.d/revive-session stop`): kill the child, remove the pid file, exit 0.

- [ ] **Step 1: Write failing tests.**

```rust
#[test] fn boot_needs_enabled_and_no_back() { assert_eq!(boot_decision(true, false), BootChoice::Revive); assert_eq!(boot_decision(true, true), BootChoice::Stock); assert_eq!(boot_decision(false, false), BootChoice::Stock); }
#[test] fn three_crashes_in_window_give_up() { let mut t = CrashTracker::new(120, 3); assert_eq!(t.record(0, false), Verdict::Restart); assert_eq!(t.record(30, false), Verdict::Restart); assert_eq!(t.record(60, false), Verdict::GiveUp); }
#[test] fn crashes_outside_window_restart() { let mut t = CrashTracker::new(120, 3); t.record(0, false); t.record(100, false); assert_eq!(t.record(300, false), Verdict::Restart); }
#[test] fn clean_exit_resets() { let mut t = CrashTracker::new(120, 3); t.record(0, false); t.record(1, false); t.record(2, true); assert_eq!(t.record(3, false), Verdict::Restart); }
#[test] fn boot_check_cli_with_revive_root() { /* REVIVE_ROOT temp dir, no ENABLED → run built binary with --boot-check → exit code != 0; create var/ENABLED → exit code 0 (key_held fails on host → treated as not held) */ }
#[test] fn return_to_stock_removes_flag() { /* REVIVE_ROOT temp, touch DONT_START_FRAMEWORK, call return_to_stock with a test hook that replaces the framework command by `true` */ assert!(!flag.exists()); }
```

(`return_to_stock` takes the framework command from `REVIVE_FRAMEWORK_CMD`, default `/etc/init.d/framework`, so the test can substitute `true`.)

- [ ] **Step 2:** `cargo test -p revive-session`. Expected: FAIL.
- [ ] **Step 3: Implement.** `--boot-check`: `enabled = paths.enabled_flag().exists()`; `back_held = InputReader::open(["/dev/input/event0"]).and_then(|r| r.key_held(158)).unwrap_or(false)`.
- [ ] **Step 4:** `cargo test -p revive-session`. Expected: PASS.
- [ ] **Step 5: Commit** `feat(session): boot check, supervisor, crash fallback, hand-offs`.

---

### Task 10: Enable on the device, reboot tests, docs

**Files:**
- Create: `tools/enable-revive.sh` (over SSH: `mkdir -p /var/local/revive && touch /var/local/revive/ENABLED`; install `plugins/koreader/app.toml` to `/mnt/us/revive/apps/koreader/`), `tools/disable-revive.sh` (remove `ENABLED` and `/mnt/us/DONT_START_FRAMEWORK`)
- Modify: `docs/revive.md` (v2 section), `docs/status.md` (Revive row → v2 foundation done), `README.md` (screenshot from `revive-preview --screen today`)

- [ ] **Step 1:** Deploy the release build, run `tools/enable-revive.sh <ip>`.
- [ ] **Step 2: Boot into Revive.** Reboot (`ssh … reboot`). Expected: Today page after boot, no Amazon UI. `ssh … cat /mnt/us/revive/logs/session.log` shows `session start`.
- [ ] **Step 3: Escape at boot.** Reboot while holding **Back**. Expected: Amazon UI starts; `/mnt/us/DONT_START_FRAMEWORK` absent. Reboot normally → Revive again.
- [ ] **Step 4: This-boot-only return.** More → Return to Amazon UI (hold Select). Expected: Amazon UI; reboot → Revive again (enable flag untouched).
- [ ] **Step 5: Crash fallback.** Temporarily replace `bin/home` with a script that `exit 1`s, then reboot. Expected: within about 10 s the Amazon UI starts and the log has the crash line. Restore the binary.
- [ ] **Step 6: KOReader round trip.** Read tab → KOReader opens; exit KOReader → Revive Today page returns.
- [ ] **Step 7: Docs and screenshots.** Update the docs listed above, with a real screenshot (`fbgrab` from USBNetwork: `/mnt/us/usbnet/bin/fbgrab /mnt/us/revive/today.png`; invert if needed) next to the preview PNG.
- [ ] **Step 8: Commit** `docs: Revive v2 foundation on device; enable/disable scripts` and push.
