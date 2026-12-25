#!/bin/sh
# Lance une commande sans réseau, sous un écran virtuel. La seule route vers
# l'extérieur mène à une carte factice qui compte les paquets : un seul, DNS
# compris, et le test échoue. Demande `unshare`, `ip` et `xvfb-run`.
if [ -z "$UF_OFFLINE" ]; then
  export UF_OFFLINE=1 GDK_BACKEND=x11
  unset WAYLAND_DISPLAY DISPLAY
  [ "$(id -u)" = 0 ] || root=--map-root-user
  exec unshare $root --net --mount sh "$0" "$@"
fi
set -e
names=$(mktemp)
echo "nameserver 192.0.2.53" >"$names"
mount --bind "$names" "$(readlink -f /etc/resolv.conf)"
# Exigé par `sshd`, normalement créé par son service.
mkdir -p /run/sshd 2>/dev/null || true
ip link set lo up
ip link add dehors type dummy
echo 1 >/proc/sys/net/ipv6/conf/dehors/disable_ipv6
ip addr add 192.0.2.1/24 dev dehors
ip link set dehors arp off up
ip route add default dev dehors
code=0
xvfb-run -a dbus-run-session -- "$@" || code=$?
sent=$(awk '$1 == "dehors:" { print $11 }' /proc/net/dev)
echo "paquets vers l'extérieur : $sent"
[ "$sent" = 0 ] || exit 1
exit $code
