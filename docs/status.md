# Status: what is done, what is broken, what is next

Last surveyed: **6 Dec 2026**. First read-only from the USB drive, then over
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
| Suspend/resume via powerd | Shown in the Dec 3 logs ([doc](power-experiments.md)) |

## Works, but needs attention 🟡

| Part | Issue |
|------|-------|
| **Revive** home screen | Binaries and boot hook recovered, **Rust source lost**. Disabled on the device. Needs to be rebuilt as source ([doc](revive.md)) |
| Revive sleep / RTC wake | Every power action was skipped while KOReader was in front (`session.log`). Scheduled wake never tested end-to-end |
| RTC self-wake | Not proven without USB attached; suspend drain not measured |
| Weather | `weather_lat`/`weather_lon` settings exist; no network code |
| "Calendar, tasks and study" | Placeholder text on the home screen only |
| SSH over Wi-Fi when asleep | The stock firmware turns Wi-Fi off when the Kindle sleeps, so the SSH session drops. Revive or a keep-awake setting must handle this during development |

## Bugs 🔴

| # | Bug | Evidence | Priority |
|---|-----|----------|----------|
| 1 | **USBNet over the cable carries no traffic.** The Kindle has `usb0` up at `192.168.15.244`, but nothing crosses the cable (ECM: no carrier; RNDIS: transmit timeouts and receive errors) | Computer kernel log; `ifconfig usb0` shows 0 packets | Low. Wi-Fi SSH replaces it for development, and the final system won't need it |
| 2 | Enumeration sometimes fails right after a mode switch (`error -71`) | Computer kernel log | Low. Replug after about 10 s |
| 3 | The FAT user partition was not cleanly unmounted | `FAT-fs: Volume was not properly unmounted` | Run `fsck.vfat -n`, repair if needed |
| 4 | Leftover disabled packages in `mrpackages/` | `*.before-repair-20261113-030912.disabled` | Cleanup |
| 5 | KUAL USBNetwork menu hides most options on K4 | Menu conditions use `-g` (grep), which fails on firmware 4 (noted in `menu.json` itself) | Edit `usbnet/etc/config` directly |

## Answered by the SSH survey ✔️

- Firmware **4.1.4**; hardware details in [architecture.md](architecture.md)
- Boot hook: `/etc/init.d/revive-boot` + `revive-session`; the flag is `/mnt/us/DONT_START_FRAMEWORK`
- `/var/local/revive` does not exist, so Revive would use built-in defaults
- Amazon files are unmodified; only five files were added to the root filesystem (`usbnet`, `usbnet-preinit`, `revive-boot`, `revive-session` and the usbNetwork command symlink)

## Roadmap

```mermaid
flowchart LR
    A["1. Understand ✅"] --> B["2. Access ✅<br/>SSH over Wi-Fi"]
    B --> C["3. Revive as source<br/>new Rust workspace in this repo"]
    C --> D["4. Boot into Revive<br/>Amazon UI off, safe way back"]
    D --> E["5. Platform<br/>display, fonts, refresh, power"]
    E --> F["6. Apps / plugins"]
    F --> G["7. Installer + release"]
```
