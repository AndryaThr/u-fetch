#!/bin/sh
# Démarre le domaine, attend qu'il authentifie, puis le serveur HTTP.
set -e
samba --foreground --no-process-group --debug-stdout &
until ntlm_auth --username=ada --password=Passw0rd --domain=UFETCH >/dev/null 2>&1; do
  sleep 0.2
done
# Tickets du client Linux : TGT et service HTTP/localhost.
until echo Passw0rd | kinit -c /tmp/ada.ccache ada >/dev/null 2>&1; do
  sleep 0.2
done
kvno -c /tmp/ada.ccache HTTP/localhost
exec python3 /srv/server.py
