#!/bin/sh
# Prépare le serveur du site (feedback, administration), une fois, en root, depuis ce
# dossier : sh setup-api.sh <utilisateur SSH de GitHub>
# Relancé, il met à jour les services sans toucher au secret ni à la base.
set -eu
user=${1:?"utilisateur SSH manquant : sh setup-api.sh <utilisateur>"}
id "$user" >/dev/null
cd "$(dirname "$0")"

apt-get install -y -qq curl age sudo openssl
id u-fetch >/dev/null 2>&1 || adduser --system --group --home /var/lib/u-fetch u-fetch
install -d /opt/u-fetch
install -d -o "$user" -g "$(id -gn "$user")" /srv/u-fetch-incoming
install -d -m 700 /etc/u-fetch /var/backups/u-fetch
if [ ! -f /etc/u-fetch/api.env ]; then
  install -m 600 api.env.example /etc/u-fetch/api.env
  sed -i "s/^UF_API_SECRET=.*/UF_API_SECRET=$(openssl rand -hex 32)/" /etc/u-fetch/api.env
fi
install -m 755 update-api.sh /usr/local/sbin/u-fetch-update-api
install -m 755 backup.sh /usr/local/sbin/u-fetch-backup
install -m 644 u-fetch-api.service u-fetch-backup.service u-fetch-backup.timer /etc/systemd/system/

# Le seul droit de root donné à cet utilisateur, sans argument possible.
rule=$(mktemp)
echo "$user ALL=(root) NOPASSWD: /usr/local/sbin/u-fetch-update-api \"\"" > "$rule"
visudo -cf "$rule"
install -m 440 "$rule" /etc/sudoers.d/u-fetch
rm "$rule"

systemctl daemon-reload
systemctl enable u-fetch-api
echo "prêt : lancer Nightly ou Release avec « serveur » coché"
