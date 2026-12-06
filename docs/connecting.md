# Connecting a computer to the Kindle 4

The Kindle talks to a computer in one of two USB modes. You switch between them
from **KUAL → USBNetwork → \* Toggle USBNetwork \***.

| Mode | What the computer sees | Use it for |
|------|------------------------|------------|
| **USBMS** (mass storage, the default) | A 1.4 GB drive named `Kindle` (USB id `1949:0004`) | Copying books, reading `/mnt/us` files, logs |
| **USBNet** (USB networking) | A network card "RNDIS/Ethernet Gadget" (USB id `0525:a4a2`) | SSH into the Kindle's Linux system |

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

## Known problem (open)

> **Status: not solved.** See [status.md](status.md#bugs).

With *SSH at boot* enabled, the Kindle comes up as a network card but **its side
of the link never comes up**:

- In ECM mode the computer reports `NO-CARRIER`.
- In RNDIS mode the computer's transmissions time out, and every frame from the
  Kindle is counted as an RX error.

In both modes the gadget driver (`g_ether`) is loaded, but the Kindle's `usb0`
interface is never brought up with `192.168.15.244`. The suspected cause is the
interaction with Revive, which replaces the stock framework at boot. This needs
checking from a shell.

Workarounds until it is fixed:

- Toggle USBNetwork manually after boot (unplugged, see Rule 1).
- Or use **SSH over Wi-Fi**: KUAL → USBNetwork → *Allow SSH over WiFi*, then
  join the same Wi-Fi network as the computer. The Kindle 4 supports 2.4 GHz only.
