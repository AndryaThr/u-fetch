#!/bin/sh
# /usr/local/sbin/u-fetch-backup : copie cohérente de la base, chiffrée pour la clé
# publique de /etc/u-fetch/backup.pub (`age`). La clé privée n'est pas sur le serveur.
# Les copies sont gardées 30 jours, comme le dit la page de confidentialité.
set -eu
umask 077
to=/var/backups/u-fetch
key=/etc/u-fetch/backup.pub
mkdir -p "$to"
work=$(mktemp -d /var/lib/u-fetch/backup.XXXXXX)
trap 'rm -rf "$work"' EXIT
chown u-fetch: "$work"

set -a
. /etc/u-fetch/api.env
set +a
runuser -u u-fetch -- /opt/u-fetch/u-fetch-api backup "$work/base.db"
file=$to/u-fetch-$(date -u +%Y-%m-%d).db.age
age --recipients-file "$key" --output "$file.part" "$work/base.db"
mv "$file.part" "$file"
find "$to" -name 'u-fetch-*.db.age' -mtime +29 -delete
# La copie laissée par la dernière mise à jour suit la même durée.
find /var/lib/u-fetch-previous -maxdepth 0 -mtime +29 -exec rm -rf {} + 2>/dev/null || true
