#!/bin/sh
# Dans un conteneur Debian, Ubuntu ou Fedora : installation du paquet de /packages, mise à
# jour depuis celui de /previous s'il y en a un, puis désinstallation. Les données d'un
# utilisateur restent.
set -eux
data=$HOME/.local/share/u-fetch
mkdir -p "$data" && echo garde > "$data/temoin"

if command -v apt-get >/dev/null; then
  export DEBIAN_FRONTEND=noninteractive
  apt-get update -qq
  suffix=deb
  add() { apt-get install -y -qq "$1"; }
  remove() { apt-get remove -y -qq "$(dpkg-deb -f "$1" Package)"; }
else
  suffix=rpm
  add() { dnf install -y -q --nogpgcheck "$1"; }
  remove() { dnf remove -y -q "$(rpm -qp --qf '%{NAME}' "$1")"; }
fi

new=$(ls /packages/*/*."$suffix") # rangés par version
old=$(ls /previous/*."$suffix" 2>/dev/null || true)
[ -z "$old" ] || { add "$old"; ufetch --version; }
add "$new"
version=$(basename "$new" | grep -oE '[0-9]+\.[0-9]+\.[0-9]+' | head -n 1)
ufetch --version | grep -F "$version"
app=$(command -v u-fetch)
# Toutes ses bibliothèques sont là.
if ldd "$app" | grep 'not found'; then exit 1; fi
remove "$new"
hash -r # `dash` rendrait sinon l'emplacement retenu de `ufetch`, déjà lancé
if command -v u-fetch || command -v ufetch; then exit 1; fi
grep garde "$data/temoin"
