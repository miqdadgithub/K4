# Status: what is done, what is broken, what is next

Last surveyed: **6 Dec 2026**, read-only, from the Kindle's USB drive. No root
shell yet.

## Done and working ✅

| Part | Notes |
|------|-------|
| Jailbreak + developer keys | Custom packages install through MRInstaller |
| KUAL 2.7.37 | Launcher menu works |
| MRInstaller | Installed USBNetwork successfully (log Jul 27) |
| USBNetwork 0.57.N | Installed; toggling works when **unplugged** ([connecting.md](connecting.md)) |
| KOReader v2026.07.1 | Runs; input devices detected correctly |
| Kindle Companion plugin | Source recovered intact: notebook, prompts, book picker, sleep screens ([doc](kindle-companion.md)) |
| Sleep-screen collections + GCIDE dictionary | Installed; credits manifest recovered |
| Suspend/resume via powerd | Shown in the Dec 3 logs ([doc](power-experiments.md)) |

## Works, but needs attention 🟡

| Part | Issue |
|------|-------|
| **Revive** home screen | Binaries recovered, **source lost**. Currently disabled on the device. Must be rebuilt as source, either by reconstruction from the decompiled code or by a clean rewrite ([doc](revive.md)) |
| Revive sleep / RTC wake | Every power action was skipped while KOReader was in front (`session.log`). The scheduled wake was never tested end-to-end |
| RTC self-wake | Not proven without USB attached; suspend drain not measured |
| Weather | `weather_lat` / `weather_lon` settings exist, but there is no network code |
| "Calendar, tasks and study" | Promised on the home screen, not implemented |

## Bugs 🔴

| # | Bug | Evidence | Next step |
|---|-----|----------|-----------|
| 1 | **USBNet at boot: the link never comes up.** The gadget enumerates (`0525:a4a2`), but there's no carrier in ECM mode, and in RNDIS mode transmissions time out and incoming frames are all errors | Kernel log on the computer, 6 Dec | Get a shell over Wi-Fi or a manual toggle, then read `/var/log/messages`, `ifconfig usb0`, and the usbnet init script |
| 2 | Enumeration sometimes fails right after a mode switch (`error -71`) | Kernel log on the computer, 6 Dec | Replug after about 10 s; check the cable |
| 3 | The FAT user partition was not cleanly unmounted | `FAT-fs: Volume was not properly unmounted` | Run `fsck.vfat -n` read-only, then repair if needed |
| 4 | Leftover disabled packages in `mrpackages/` | `*.before-repair-20261113-030912.disabled` | Delete after confirming they're not needed |

## Unknown, needs a root shell ❓

- Exact Amazon firmware version (`/etc/prettyversion.txt`)
- How Revive hooks into boot (init script name, where `DONT_START_FRAMEWORK` lives)
- Current `/var/local/revive/settings.toml` values
- What else changed on the root filesystem

## Roadmap

```mermaid
flowchart LR
    A["1. Understand<br/>(this survey) ✅"] --> B["2. Fix access<br/>SSH over USB or Wi-Fi"]
    B --> C["3. Dump rootfs<br/>read-only, analyse with REA"]
    C --> D["4. Recover Revive<br/>as source in this repo"]
    D --> E["5. Fix bugs<br/>USBNet, sleep/wake"]
    E --> F["6. Design<br/>fonts, layout, refresh, settings"]
    F --> G["7. Apps<br/>calendar, tasks, study, weather"]
    G --> H["8. Release<br/>one-click install for other K4 owners"]
```
