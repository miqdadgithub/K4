# System architecture: the Kindle 4 and Revive

Device: **Kindle 4 Non-Touch (2011)**, board "MX50 YOSHI". Read from the device over SSH:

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
        KO["KOReader"]
        KUAL["KUAL launcher"]
        USBN["USBNetwork<br/>(dropbear SSH, busybox tools)"]
        MRI["MRInstaller"]
    end
    subgraph L3["Jailbreak"]
        JB["Jailbreak (installed with community tools,<br/>see the MobileRead forums)"]
    end
    subgraph L2["Original firmware 4.1.4, unchanged"]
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

The **kernel and the original firmware are unchanged**. Everything Revive adds lives
on the user partition (`/mnt/us`, the USB drive), except a few small pieces on
the root filesystem:

| Where | What |
|-------|------|
| `/mnt/us/extensions/` | KUAL extensions: `usbnet`, `koreader`, `MRInstaller` |
| `/mnt/us/usbnet/` | USBNetwork: binaries, `etc/config`, the `auto` flag (start SSH at boot) |
| `/mnt/us/koreader/` | KOReader plus the `kindlecompanion.koplugin` plugin |
| `/mnt/us/KindleCompanion/` | Wallpaper collections (with a credits list) |
| `/mnt/us/revive/` | Revive programs (`bin/`), logs, `TZ`, calendar and task files (`data/`) |
| `/var/local/revive/` (rootfs) | Revive `settings.toml`, enable flag |
| `/etc/init.d/usbnet`, `usbnet-preinit` (rootfs) | USBNetwork boot scripts (rc5 `S62`, `S82`) |
| `/etc/init.d/revive-boot`, `revive-session` (rootfs) | Revive boot hook (rc5 `S01`, `S94`, `S97`), source in [`rootfs/etc/init.d`](../rootfs/etc/init.d) |

## Boot sequence

Runlevel 5 order (`/etc/rc5.d`), with the additions from USBNetwork and Revive in **bold**:

**S01revive-boot** → S30network → S60dbus → **S62usbnet-preinit** → S66powerd → S70wifid → S80volumd → S81usbnetd → **S82usbnet** → S90lipc-daemon → **S94revive-boot** → S95framework → S96boot_finished → **S97revive-session** → S98governor

```mermaid
sequenceDiagram
    participant I as init (rc5)
    participant U as S82 usbnet
    participant RB as S01 and S94 revive-boot
    participant F as S95 framework
    participant RS as S97 revive-session
    I->>RB: draw our picture
    I->>U: /mnt/us/usbnet/auto exists → USBNet mode + SSH
    I->>RB: revive-session --boot-check
    alt Revive enabled and Back not held
        RB->>RB: touch /mnt/us/DONT_START_FRAMEWORK, hide eips until S97
    else otherwise
        RB->>RB: rm /mnt/us/DONT_START_FRAMEWORK
    end
    I->>F: framework start
    alt DONT_START_FRAMEWORK exists
        F-->>F: skip Amazon UI (its "not starting framework" screen stays hidden)
        I->>RS: start revive-session → runs "home"
    else
        F->>F: start Amazon Java UI (cvm)
        Note over RS: S97 does nothing
    end
```

When Revive is not enabled there is no `ENABLED` flag and no `DONT_START_FRAMEWORK`,
so the Amazon UI starts as usual.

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

## How this project started

The project began with an unsupported Kindle 4 that still worked well but no
longer had a future with the original software. A first version of Revive was
written for it; when its source code was lost, the compiled programs were
studied ([reverse-engineering.md](reverse-engineering.md)) and Revive was
rebuilt from scratch as open source code in this repository.
