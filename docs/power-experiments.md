# Power and wake experiments (3 Dec 2026)

Raw logs: [`evidence/logs/powertest.log`](../evidence/logs/powertest.log),
[`evidence/logs/waketest.log`](../evidence/logs/waketest.log).

These tests checked whether the Kindle 4 can **sleep properly and wake itself up
on a timer**. A home screen needs that to refresh things like the clock and
weather without draining the battery.

## What was measured

The test scripts logged these values every 5–15 s from `lipc-get-prop
com.lab126.powerd …` and sysfs:

`uptime · powerd state · battery % · battery mV · battery mA · charging · Wi-Fi state · CPU MHz`

```mermaid
stateDiagram-v2
    [*] --> active
    active --> screenSaver: idle timeout
    screenSaver --> readyToSuspend: ~60 s
    readyToSuspend --> suspended: ~45 s (Wi-Fi turned off first)
    suspended --> screenSaver: RTC alarm / button / USB plug
    screenSaver --> active: button
```

## Observations

| Test | Result |
|------|--------|
| Active, Wi-Fi connected, 800 MHz | Battery current between −5 and −16 mA (97 %, about 4.14 V) |
| Screensaver → suspend | Worked. powerd went `screenSaver → readyToSuspend → suspended` in about 100 s, and Wi-Fi dropped `CONNECTED → READY → NA` before suspend |
| `rtcWakeup=120` set at screensaver | The device resumed after a 222 s gap, but the charger was attached at that moment (`chg=1`). That test can't tell an RTC wake from a USB wake |
| `RTC_ARMED_180` during readyToSuspend | Suspended at 18:23:13, resumed at 18:24:10 (`powerd: System resumed`) and went back to `screenSaver`. Resuming works; the exact wake source was not logged |
| Current while suspended | Not measured (`susp_mA=0`, because you can't read it while asleep) |

## Conclusions so far

- Suspend and resume through powerd work, and the events (`suspending`,
  `resuming`, `goingToScreenSaver`, `readyToSuspend`) reach listeners through
  `lipc-wait-event`. Revive's `revive-session` uses exactly these events.
- **Still open:** proving that an RTC alarm alone wakes the device, with no USB
  attached, and measuring the drain per day while asleep with periodic wakes.
