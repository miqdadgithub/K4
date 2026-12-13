# Status: what works, what is not tested yet, what is next

Last updated: **13 Dec 2026**, after Plan 2 (Calendar and Tasks).

## Works ✅

| Part | Notes |
|------|-------|
| Boot into Revive | Two small start-up scripts that use the Kindle's own `DONT_START_FRAMEWORK` switch ([`rootfs/etc/init.d`](../rootfs/etc/init.d)). Verified on a Kindle 4 |
| Ways back to the Amazon UI | More → hold Select (this boot), `tools/disable-revive.sh` (permanent), automatic fallback after repeated crashes. Verified on a Kindle 4 |
| Today page | Clock, date, greeting, Wi-Fi, battery, TODAY card with today's events and due tasks |
| Read → KOReader → back | Verified on a Kindle 4 |
| Calendar | Month view, day agenda, repeating events (daily, weekly on chosen days, monthly, yearly, end date, "this event only") |
| Tasks | Due dates, overdue marking, tick off, edit, delete |
| On-screen keyboard | Driven with the 5-way pad |
| Calendar files | Standard `.ics` in `/mnt/us/revive/data/`; unknown content is kept; saves are atomic with a `.bak` copy; outside changes are reloaded |
| E-ink | Greyscale updates without flashing (mode 2), clearing refresh at start, after KOReader and every 8th update (mode 3). Dark text without flashing verified on a Kindle 4 ([details](revive.md#e-ink-notes-update-modes)) |
| Tests on the computer | All crates, including the supervisor and the calendar code |
| Kindle Companion (KOReader plugin) | Works ([doc](kindle-companion.md)) |
| SSH over Wi-Fi (USBNetwork) | Recommended way to install and develop ([doc](connecting.md)) |

## Not yet verified on a device 🟡

| Part | Notes |
|------|-------|
| Plan 2 walk-through on the Kindle | Adding, editing and ticking events and tasks with the 5-way pad. Covered by tests on the computer; the full walk-through on a device is still to do |
| Hold Back at boot | Should give the Amazon UI for that boot. Logic covered by tests only |
| Sleep and wake | Revive does not manage sleep yet (Plan 3). **Do not leave Revive enabled and unattended for long** |
| RTC self-wake | Resume after a timer works through `powerd`, but a timer wake alone (no USB attached) has not been proven, and the drain while asleep is not measured ([doc](power-experiments.md)) |
| Weather | Placeholder only (Plan 3) |

## Known issues 🔴

| # | Issue | Priority |
|---|-------|----------|
| 1 | If the TODAY card becomes empty at midnight while it has the focus, the next Down or Select press is ignored | Low. Press again |
| 2 | A Revive program that hangs (without crashing) is not detected, so the Amazon UI is not started | Low. Restart while holding Back, or disable over SSH |
| 3 | USB-cable networking carries no traffic (`usb0` is up but no packets cross the cable) | Low. SSH over Wi-Fi replaces it ([doc](connecting.md#known-problem-usb-cable-networking)) |
| 4 | USB enumeration sometimes fails right after switching USB modes (`error -71`) | Low. Replug after about 10 s |
| 5 | The KUAL USBNetwork menu hides most options on the Kindle 4 (its menu conditions fail on firmware 4) | Edit `usbnet/etc/config` directly |
| 6 | The stock firmware turns Wi-Fi off when the Kindle sleeps, so SSH sessions drop | Wake the Kindle, or keep it awake while you work |

## Roadmap

```mermaid
flowchart LR
    P1["Plan 1 ✅<br/>foundation, boot,<br/>ways back"] --> P2["Plan 2 ✅<br/>Calendar, Tasks,<br/>keyboard, .ics"]
    P2 --> P3["Plan 3<br/>sleep, sleep screen,<br/>weather, clock sync"]
    P3 --> P4["Plan 4<br/>Books list, Settings,<br/>plugins, installer"]
```

- **Plan 3, power:** sleep and wake, a sleep screen, weather, setting the
  clock from the network. Until this is done, don't leave Revive enabled
  unattended.
- **Plan 4:** the Read tab shows a list of your books and opens the chosen one
  in KOReader; a Settings screen; plugins in the More tab; a one-step
  MRInstaller package for other Kindle 4 owners.
