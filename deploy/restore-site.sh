#!/bin/sh
# Remet en ligne le site d'avant le dernier déploiement, sans toucher aux paquets :
#   ssh <vps> sh -s < deploy/restore-site.sh
set -eu
backup=$HOME/u-fetch-backup
[ -s "$backup/index.html" ] || { echo "aucune sauvegarde dans $backup" >&2; exit 1; }
rsync -rlt --omit-dir-times --delete-delay --delay-updates \
  --exclude=/.well-known/ --filter='P /downloads/*/' --filter='P /downloads/versions.json' \
  "$backup/" /var/www/u-fetch/
echo "site précédent rétabli"
