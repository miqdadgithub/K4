# System architecture: the K4 as it is today

Device: **Kindle 4 Non-Touch, silver (2011)**, board "Amazon.com MX50 YOSHI",
board id `0x0E`, serial prefix `B00E`. Confirmed over SSH:

| | |
|---|---|
| Firmware | **Kindle 4.1.4** (`001-H303_yoshi-354363`), the last K4 release |
| Kernel | Linux 2.6.31-rt11-lab126 (built Jan 2013), BusyBox 1.7.2 |
| CPU | Freescale i.MX50, ARM Cortex-A8 (ARMv7, **NEON** + VFPv3), 800 MHz, `ondemand` governor |
| RAM | 256 MB |
| Display | 600×800, **8 bits per pixel** framebuffer (`/dev/fb0`, stride 600), 16 grey levels, EPDC e-ink controller |
| Storage | `/` 349 MB (read-only), `/var/local` 31 MB, user drive `/mnt/us` 1.4 GB (FAT) |
| Wi-Fi | Atheros AR6003 (`ar6003` module), 2.4 GHz only |
| Input | `tequila-keypad` (pages, Home, Menu), `fiveway`, `volume` |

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
    subgraph L2["Amazon firmware 4.1.4, stock, unchanged"]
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
| `/etc/init.d/usbnet`, `usbnet-preinit` (rootfs) | USBNetwork boot scripts (rc5 `S62`, `S82`) |
| `/etc/init.d/revive-boot`, `revive-session` (rootfs) | Revive boot hook (rc5 `S94`, `S97`), source in [`rootfs/etc/init.d`](../rootfs/etc/init.d) |

## Boot sequence today

Runlevel 5 order (`/etc/rc5.d`), with our additions in **bold**:

S30network → S60dbus → **S62usbnet-preinit** → S66powerd → S70wifid → S80volumd → S81usbnetd → **S82usbnet** → S90lipc-daemon → **S94revive-boot** → S95framework → S96boot_finished → **S97revive-session** → S98governor

```mermaid
sequenceDiagram
    participant I as init (rc5)
    participant U as S82 usbnet
    participant RB as S94 revive-boot
    participant F as S95 framework
    participant RS as S97 revive-session
    I->>U: /mnt/us/usbnet/auto exists → USBNet mode + SSH
    I->>RB: revive-session --boot-check
    alt Revive enabled and Back not held
        RB->>RB: touch /mnt/us/DONT_START_FRAMEWORK
    else otherwise
        RB->>RB: rm /mnt/us/DONT_START_FRAMEWORK
    end
    I->>F: framework start
    alt DONT_START_FRAMEWORK exists
        F-->>F: skip Amazon UI (draws "not starting framework" screen)
        I->>RS: start revive-session → runs "home"
    else
        F->>F: start Amazon Java UI (cvm)
        Note over RS: S97 does nothing
    end
```

**Today Revive is disabled.** There is no enable flag and no `DONT_START_FRAMEWORK`,
so the Amazon UI starts.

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
| Dec 6 | Revive found disabled; device surveyed over USB and SSH (Wi-Fi); this documentation written |
