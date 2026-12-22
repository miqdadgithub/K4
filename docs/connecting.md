# Connecting a computer to the Kindle 4

The Kindle talks to a computer in one of two USB modes. You switch between them
from **KUAL → USBNetwork → \* Toggle USBNetwork \***.

| Mode | What the computer sees | Use it for |
|------|------------------------|------------|
| **USBMS** (mass storage, the default) | A 1.4 GB drive named `Kindle` (USB id `1949:0004`) | Copying books, reading `/mnt/us` files, logs |
| **USBNet** (USB networking) | A network card "RNDIS/Ethernet Gadget" (USB id `0525:a4a2`) | SSH into the Kindle's Linux system |

While **Revive** runs, the cable is neither: it only charges, because a computer
holding the USB drive would stop the Kindle from sleeping. Copy books over Wi-Fi,
or start the Amazon UI first (Settings → Advanced).

```mermaid
flowchart LR
    A["Kindle in USBMS<br/>(drive)"] -- "unplug → KUAL toggle → plug in" --> B["Kindle in USBNet<br/>(network card)"]
    B -- "unplug → KUAL toggle → plug in" --> A
    B -- "ssh root@192.168.15.244" --> C["Kindle shell<br/>(dropbear SSH)"]
```

## Rule 1: unplug before you toggle

The USBNetwork toggle **refuses to run while the cable is plugged in**. It prints
a short "must not be plugged in" message and does nothing else. The correct order
is always:

1. Unplug the cable.
2. KUAL → USBNetwork → *Toggle USBNetwork*. Wait for the message at the bottom of
   the screen, for example `switching from usbnet to usbms … stopping sshd`.
3. Plug the cable in.

## Addresses

From `usbnet/etc/config` (unchanged from the defaults):

| Side | Address |
|------|---------|
| Kindle | `192.168.15.244` |
| Computer | `192.168.15.201/24` |

### Linux computer (NetworkManager), no sudo needed

NetworkManager calls the interface something like `enp4s0f4u2`. The name changes
with the USB port. Give it the computer's address for this session:

```bash
nmcli device modify enp4s0f4u2 ipv4.method manual ipv4.addresses 192.168.15.201/24
```

```bash
ssh root@192.168.15.244
```

### RNDIS instead of CDC-ECM

The gadget offers two USB configurations: CDC-ECM (config 1) and RNDIS
(config 2). Linux picks ECM. [`tools/kindle-rndis.sh`](../tools/kindle-rndis.sh)
switches the computer to RNDIS (it needs sudo).

## SSH over Wi-Fi (recommended for development)

This is the easiest way to work with the Kindle during development.

**With Revive installed** you need only step 2 (your key) and **Settings → Advanced →
Remote access → On**, then step 4. Revive's switch takes keys only
([details](revive.md#remote-access)). The other steps are for a Kindle without Revive.

1. **Enable Wi-Fi SSH.** The KUAL menu item *Allow SSH over WiFi* does not show
   up on the K4 (the menu's `-g` conditions fail on firmware 4), so set it in the
   config file instead, with the Kindle mounted as a drive:

   ```
   usbnet/etc/config:   K3_WIFI="true"
   ```

   This starts SSH on Wi-Fi as well, opens port 22 on `wlan0`, and **turns off
   password-free login**, so you need a key (next step).

2. **Add your public key** as a new line in `usbnet/etc/authorized_keys`:

   ```bash
   ssh-keygen -t ed25519 -f ~/.ssh/kindle_k4_ed25519 -C my-computer
   cat ~/.ssh/kindle_k4_ed25519.pub >> /run/media/$USER/Kindle/usbnet/etc/authorized_keys
   ```

3. Eject, unplug, then **KUAL → USBNetwork → \* Toggle USBNetwork \***, and join
   the same 2.4 GHz Wi-Fi network as your computer.

4. Find the Kindle (its address appears in the router or phone hotspot client
   list) and connect:

   ```bash
   ssh -i ~/.ssh/kindle_k4_ed25519 root@<kindle-ip>
   ```

The stock firmware turns Wi-Fi off when the Kindle goes to sleep. Press a button
to wake it, or keep it awake while you work.

## What this changes on the device

Setting up SSH over Wi-Fi changes two files on the user drive, nothing else:

| File | Change |
|------|--------|
| `/mnt/us/usbnet/etc/authorized_keys` | One line added: your public key |
| `/mnt/us/usbnet/etc/config` | `K3_WIFI="false"` → `"true"` (not needed with Revive's switch) |

## Known problem: USB cable networking

> **Status: open, low priority.** Wi-Fi SSH replaces it for development, and
> the final system does not depend on it.

The Kindle brings up `usb0` at `192.168.15.244` correctly (checked over SSH),
but nothing crosses the cable:

- In ECM mode the computer reports `NO-CARRIER`.
- In RNDIS mode the computer's transmissions time out and the frames it receives
  are all errors.
- `ifconfig usb0` on the Kindle shows 0 packets in both directions.

The next step, if we ever need it, is to test with the cable plugged in while
watching both ends over Wi-Fi SSH.
