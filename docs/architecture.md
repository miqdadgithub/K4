# System architecture: the K4 as it is today

Device: **Kindle 4 Non-Touch, silver (2011)**, board id `0x0E`, serial prefix `B00E`.
Freescale i.MX508 ARM CPU (800 MHz), 256 MB RAM, 600×800 e-ink screen with 16
greys, 2 GB flash (1.4 GB user drive). Wi-Fi is 802.11 b/g/n, 2.4 GHz only.
Input is keys only: 5-way, page buttons, Home, Menu, Back and a keyboard button.

## Layers

```mermaid
flowchart TB
    subgraph L5["Our layer (this project)"]
        REV["Revive<br/>home + revive-session (Rust)"]
        KC["Kindle Companion<br/>KOReader plugin (Lua)"]
        ART["Sleep-screen collections<br/>+ GCIDE dictionary"]
    end
    subgraph L4["Community apps"]
        KO["KOReader v2026.07.1"]
        KUAL["KUAL 2.7.37 launcher"]
        USBN["USBNetwork 0.57.N<br/>(dropbear SSH, busybox tools)"]
        MRI["MRInstaller (MRPI r19303)"]
    end
    subgraph L3["Jailbreak"]
        JB["Developer keys (packages signed with pubdevkey01)<br/>+ MKK 20141129 kindlet keystore"]
    end
    subgraph L2["Amazon firmware 4.x (exact version unconfirmed), stock, unchanged"]
        FW["Java framework (cvm) · booklets"]
        LAB["lab126 services:<br/>powerd · wifid · volumd · lipc bus"]
    end
    subgraph L1["Linux 2.6.31-rt11-lab126"]
        DRV["eink_fb · fsl-usb2-udc / g_ether · input event0/1/2"]
    end
    HW["Kindle 4 hardware"]

    REV --> KO
    REV --> LAB
    REV --> DRV
    KC --> KO
    KO --> DRV
    KUAL --> USBN & KO & MRI
    USBN --> DRV
    L4 --> L3 --> L2 --> L1 --> HW
```

The **kernel and Amazon firmware are unchanged**. Everything we added lives
on the user partition (`/mnt/us`, the USB drive), except a few small pieces on
the root filesystem:

| Where | What |
|-------|------|
| `/mnt/us/extensions/` | KUAL extensions: `usbnet`, `koreader`, `MRInstaller` |
| `/mnt/us/usbnet/` | USBNetwork: binaries, `etc/config`, the `auto` flag (start SSH at boot) |
| `/mnt/us/koreader/` | KOReader plus the `kindlecompanion.koplugin` plugin |
| `/mnt/us/KindleCompanion/` | Wallpaper collections (with a credits list) |
| `/mnt/us/revive/` | Revive binaries, logs, `TZ` |
| `/var/local/revive/` (rootfs) | Revive `settings.toml`, enable flag |
| `/etc/init.d/…` (rootfs) | USBNetwork init script; the Revive boot hook (*not yet inspected*) |

## Boot sequence today

```mermaid
sequenceDiagram
    participant K as Kernel
    participant I as init (rc scripts)
    participant U as usbnet init
    participant R as revive-session --boot-check
    participant F as Amazon framework
    K->>I: boot
    I->>U: usbnet/auto exists → load g_ether (USBNet mode)
    Note over U: Bug: usb0 never comes up<br/>(see status.md)
    I->>R: Revive hook (if installed and enabled)
    alt Revive enabled and no key held
        R->>R: supervise "home", handle powerd events
    else key held / disabled / crash loop
        R->>F: /etc/init.d/framework start
    end
    Note over F: Current state: Revive disabled,<br/>so the stock UI starts
```

## Data and control paths

- **Display**: Revive writes raw 8-bit pixels to `/dev/fb0` and requests
  e-ink update modes through `/sys/devices/platform/eink_fb.0/*`. KOReader uses
  FBInk.
- **Input**: `/dev/input/event0` is `tequila-keypad` (page, home, menu),
  `event1` is `fiveway`, and `event2` is `volume`. The names come from
  KOReader's log.
- **System state**: everything goes through the **lipc** bus. `powerd` provides
  `battLevel`, `isCharging`, `state`, `rtcWakeup` and the suspend/resume
  events. `wifid` provides `cmState` and `signalStrength`.
- **Computer link**: USBMS drive or USBNet + SSH. See [connecting.md](connecting.md).

## History (from file dates and logs)

| Date (2026) | Event |
|-------------|-------|
| May 10 | First work on the device: old Amazon books moved to trash, update attempt (`update.bin.tmp.partial`) |
| Jul 6 | KUAL installed; KOReader v2026.07.1 first run |
| Jul 27 | USBNetwork 0.57.N installed through MRInstaller; SSH key `kindle-k4` added |
| Nov 13 | Kindle Companion plugin and wallpapers; `mrpackages` repaired |
| Dec 3 | Power and wake experiments ([power-experiments.md](power-experiments.md)) |
| Dec 4 | Revive built and installed |
| Dec 6 | Revive disabled from the device (held Select); this documentation written |
