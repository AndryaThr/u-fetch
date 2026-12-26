#!/bin/sh
# /usr/local/sbin/u-fetch-update-api, lancé par root (sudo) après l'envoi du nouveau
# binaire dans /srv/u-fetch-incoming. Copie de la base, remplacement, contrôle de
# l'état ; sinon retour au binaire et à la base d'avant.
set -eu
umask 077
new=/srv/u-fetch-incoming/u-fetch-api
app=/opt/u-fetch/u-fetch-api
data=/var/lib/u-fetch
kept=/var/lib/u-fetch-previous

healthy() {
  tries=0
  while [ "$tries" -lt 20 ]; do
    curl --fail --silent --max-time 2 http://127.0.0.1:8787/api/health >/dev/null && return 0
    tries=$((tries + 1))
    sleep 1
  done
  return 1
}

[ -f "$new" ] && [ ! -L "$new" ] || { echo "rien à installer dans $new" >&2; exit 1; }
install -D -o root -g root -m 0755 "$new" "$app.new"

systemctl stop u-fetch-api
# Service arrêté : la base est entière dans ses fichiers.
rm -rf "$kept"
mkdir "$kept"
[ ! -d "$data" ] || cp -a "$data" "$kept/data"
[ ! -f "$app" ] || cp -a "$app" "$kept/u-fetch-api"
mv "$app.new" "$app"

if systemctl start u-fetch-api && healthy; then
  rm -f "$new"
  echo "u-fetch-api est à jour"
  exit 0
fi

echo "la nouvelle version ne répond pas" >&2
systemctl stop u-fetch-api || true
if [ -f "$kept/u-fetch-api" ]; then
  cp -a "$kept/u-fetch-api" "$app"
  if [ -d "$kept/data" ]; then
    # Vidé sans être remplacé : le dossier appartient à systemd.
    find "$data" -mindepth 1 -delete
    cp -a "$kept/data/." "$data/"
  fi
  systemctl start u-fetch-api
  healthy && echo "version précédente rétablie" >&2 ||
    echo "la version précédente ne répond pas non plus : journalctl -u u-fetch-api" >&2
fi
exit 1
