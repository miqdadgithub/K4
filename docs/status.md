# Status: what is done, what is broken, what is next

Last surveyed: **6 Dec 2026**. Revive v2 rows updated **10 Dec 2026**. First read-only from the USB drive, then over
**SSH via Wi-Fi** as root. Nothing on the device was changed except two
approved edits for access (see [connecting.md](connecting.md#what-we-changed-on-the-device)).

## Done and working ✅

| Part | Notes |
|------|-------|
| Jailbreak + developer keys | Custom packages install through MRInstaller |
| KUAL 2.7.37 | Launcher works |
| MRInstaller | Installed USBNetwork successfully (log Jul 27) |
| USBNetwork 0.57.N | Toggle works when **unplugged**; **SSH over Wi-Fi works** with key login |
| KOReader v2026.07.1 | Runs; input devices detected correctly |
| Kindle Companion plugin | Source recovered intact ([doc](kindle-companion.md)) |
| Sleep-screen collections + GCIDE dictionary | Installed; credits manifest recovered |
| Revive boot hook | Two clean init scripts (`S94revive-boot`, `S97revive-session`) that use Amazon's own `DONT_START_FRAMEWORK` switch. Recovered into [`rootfs/etc/init.d`](../rootfs/etc/init.d) |
| Revive v2 foundation (new Rust source in `revive/`) | Today page, top bar, tab bar, keys, partial e-ink refresh without flashing, Return to Amazon UI (hold Select), time zone, supervisor with crash fallback, deploy/enable/disable scripts. Tested on the computer and on the Kindle ([doc](revive.md#revive-v2-new-source-code-10-dec-2026)) |
| Suspend/resume via powerd | Shown in the Dec 3 logs ([doc](power-experiments.md)) |

## Works, but needs attention 🟡

| Part | Issue |
|------|-------|
| **Revive v2**: boot into Revive | Enabled once on the author's Kindle, then switched off again for the night (10 Dec); the **reboot into Revive has not been tested yet**. Also untested on the device: hold Back at boot, return to Amazon then reboot, crash fallback, and Read to KOReader and back. Until these are done, keep the escape routes at hand ([doc](revive.md#if-something-goes-wrong)) |
| Revive v2: power | Revive does not manage sleep yet, so don't leave it enabled and unattended for long. Planned in the next plans |
| Revive v2: Calendar, Tasks, Settings | Tabs exist but have no content yet. Weather shows a placeholder |
| Revive v1 binaries | Kept as a backup in `prebuilt/revive/` (source lost, replaced by v2) |
| Revive v1 sleep / RTC wake | Every power action was skipped while KOReader was in front (`session.log`). Scheduled wake never tested end-to-end |
| RTC self-wake | Not proven without USB attached; suspend drain not measured |
| Weather | v2 shows a placeholder only. `weather_lat`/`weather_lon` settings exist; no network code |
| "Calendar, tasks and study" | Empty tabs in v2 (Calendar and Tasks come next) |
| SSH over Wi-Fi when asleep | The stock firmware turns Wi-Fi off when the Kindle sleeps, so the SSH session drops. Revive or a keep-awake setting must handle this during development |

## Bugs 🔴

| # | Bug | Evidence | Priority |
|---|-----|----------|----------|
| 1 | **USBNet over the cable carries no traffic.** The Kindle has `usb0` up at `192.168.15.244`, but nothing crosses the cable (ECM: no carrier; RNDIS: transmit timeouts and receive errors) | Computer kernel log; `ifconfig usb0` shows 0 packets | Low. Wi-Fi SSH replaces it for development, and the final system won't need it |
| 2 | Enumeration sometimes fails right after a mode switch (`error -71`) | Computer kernel log | Low. Replug after about 10 s |
| 3 | The FAT user partition was not cleanly unmounted | `FAT-fs: Volume was not properly unmounted` | Run `fsck.vfat -n`, repair if needed |
| 4 | Leftover disabled packages in `mrpackages/` | `*.before-repair-20261113-030912.disabled` | Cleanup |
| 5 | KUAL USBNetwork menu hides most options on K4 | Menu conditions use `-g` (grep), which fails on firmware 4 (noted in `menu.json` itself) | Edit `usbnet/etc/config` directly |
| 6 | With the Amazon framework stopped, the e-ink driver flashes the whole screen on every update (`override_upd_mode = 0`) | Seen on the device. **Worked around in v2:** `home` sets it to 1 while running ([details](revive.md#e-ink-finding-flashing-on-every-update)) | Fixed in v2 |
| 7 | A Revive program that hangs (without crashing) is not detected, so the Amazon UI is not started | Found in review | Low. Hard reset while holding Back |

## Answered by the SSH survey ✔️

- Firmware **4.1.4**; hardware details in [architecture.md](architecture.md)
- Boot hook: `/etc/init.d/revive-boot` + `revive-session`; the flag is `/mnt/us/DONT_START_FRAMEWORK`
- On 6 Dec `/var/local/revive` did not exist, so Revive would have used built-in defaults. `tools/enable-revive.sh` creates it
- Amazon files are unmodified; only five files were added to the root filesystem (`usbnet`, `usbnet-preinit`, `revive-boot`, `revive-session` and the usbNetwork command symlink)

## Roadmap

```mermaid
flowchart LR
    A["1. Understand ✅"] --> B["2. Access ✅<br/>SSH over Wi-Fi"]
    B --> C["3. Revive as source ✅<br/>new Rust workspace in this repo"]
    C --> D["4. Boot into Revive 🟡<br/>scripts ready, reboot test open"]
    D --> E["5. Platform<br/>display, fonts, refresh, power"]
    E --> F["6. Apps / plugins"]
    F --> G["7. Installer + release"]
```
