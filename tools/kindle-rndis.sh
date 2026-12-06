#!/bin/bash
# Host-side only: switch the Kindle USB gadget from CDC-ECM (config 1) to RNDIS (config 2)
# and give the computer 192.168.15.201 on the new link. Changes nothing on the Kindle.
set -u
dev=$(for d in /sys/bus/usb/devices/*; do [ "$(cat $d/idVendor 2>/dev/null)" = 0525 ] && [ "$(cat $d/idProduct 2>/dev/null)" = a4a2 ] && echo $d; done | head -1)
[ -z "$dev" ] && { echo "Kindle gadget not found"; exit 1; }
echo "Kindle at $dev, current config $(cat $dev/bConfigurationValue)"
modprobe rndis_host
echo 2 > $dev/bConfigurationValue
sleep 3
ifc=$(ls $dev/*/net 2>/dev/null | head -1)
echo "Interface: $ifc  driver: $(basename $(readlink $dev/*:2.0/driver 2>/dev/null) 2>/dev/null)"
[ -z "$ifc" ] && { echo "No interface appeared"; exit 1; }
ip link set $ifc up
ip addr add 192.168.15.201/24 dev $ifc 2>/dev/null
sleep 2
ip -br addr show $ifc
echo "carrier=$(cat /sys/class/net/$ifc/carrier)"
ping -c3 -W1 192.168.15.244
