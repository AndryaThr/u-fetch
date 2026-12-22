# Domaine Active Directory de test (Samba) et serveur HTTP protégé par NTLM et
# Negotiate. Lancé par `cargo xtask e2e` ; ne sert qu'en local.
FROM debian:trixie-slim

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      krb5-user python3-minimal samba samba-ad-dc samba-ad-provision samba-dsdb-modules winbind \
 && rm -rf /var/lib/apt/lists/* /etc/samba/smb.conf

COPY krb5.conf /etc/krb5.conf

# Domaine créé à la construction : le conteneur démarre en quelques secondes.
# `xattr_tdb` évite les attributs étendus, réservés aux conteneurs privilégiés.
RUN samba-tool domain provision \
      --realm=UFETCH.TEST --domain=UFETCH --host-name=dc \
      --server-role=dc --dns-backend=SAMBA_INTERNAL --adminpass='Adm1n-Passw0rd' \
      --option="vfs objects = dfs_samba4 acl_xattr xattr_tdb" \
 && samba-tool user create ada Passw0rd \
 && samba-tool user setexpiry ada --noexpiry \
 && samba-tool spn add HTTP/localhost 'DC$'

COPY server.py start.sh /srv/
EXPOSE 8080
CMD ["sh", "/srv/start.sh"]
