# Mettre en ligne

Tout ce qui sert à publier u-fetch et son site. Aucun workflow ne part seul, ni sur un `git push`, ni sur une demande de fusion, ni à heure fixe. Tout se lance depuis **Actions → (workflow) → Run workflow** :

- **Test** : tous les contrôles, sur la branche choisie ; avec une version de comparaison, le banc de performances aussi ;
- **Nightly** : version d'essai de `main`, non signée, publiée sur le site ; les 7 plus récentes sont gardées. À cocher en plus : fuzzing long ;
- **Release** : paquets d'une version officielle ;
- **Windows** : paquets Windows seuls, d'une étiquette existante ou, sans étiquette, version d'essai de `main` ;
- **Deploy site** : le site, `/app/`, `/admin/` et le serveur, de la branche choisie ou d'une étiquette. À cocher : site, serveur.

Le site ne dépend pas des paquets : il se déploie quand on veut, même pendant une **Release**. Après une publication, **Release** et **Nightly** réécrivent seulement sa page de téléchargement, pour citer la nouvelle version.

Windows et Linux sont construits, essayés et publiés séparément, chacun avec ses sommes (`SHA256SUMS-windows`, `SHA256SUMS-linux`) : si l'un échoue, l'autre est publié quand même. **Re-run failed jobs** complète ensuite la version.

| Fichier                                       | Rôle                                                                               |
| --------------------------------------------- | ---------------------------------------------------------------------------------- |
| `nginx.conf`                                  | le vhost : adresses, en-têtes et limites ; lu aussi par le serveur local des tests |
| `setup-api.sh`                                | prépare le serveur du site, une fois                                               |
| `u-fetch-api.service`, `api.env.example`      | le serveur du site et ses réglages                                                 |
| `update-api.sh`                               | nouvelle version du serveur, avec retour automatique si elle ne répond pas         |
| `backup.sh`, `u-fetch-backup.{service,timer}` | sauvegarde chiffrée de chaque nuit, gardée 30 jours                                |
| `restore-site.sh`                             | remet le site d'avant le dernier déploiement                                       |
| `test-install.sh`, `test-upgrade.ps1`         | essais des paquets, lancés par `package.yml`                                       |

## 1. Préparer le serveur (une fois)

Un VPS Debian ou Ubuntu avec nginx, et Cloudflare qui y dirige `u-fetch.herilanto.com`. `UTILISATEUR` est celui de `VPS_USER` ; celui de TurboDL convient.

### Le site

Il est dans `/var/www/u-fetch`, et les paquets dans `/var/www/u-fetch/downloads/<version>/`. En root, depuis une copie de ce dossier :

```sh
install -d -o UTILISATEUR /var/www/u-fetch /var/www/u-fetch/downloads
cp nginx.conf /etc/nginx/sites-available/u-fetch
ln -s ../sites-available/u-fetch /etc/nginx/sites-enabled/u-fetch
nginx -t && systemctl reload nginx
certbot --nginx -d u-fetch.herilanto.com
```

`certbot` écrit dans le vhost : après une modification de `nginx.conf`, le copier de nouveau puis relancer `certbot --nginx`, en gardant le certificat existant.

### Le serveur du site (feedback, administration)

Il peut attendre : le site fonctionne sans lui, « serveur » décoché dans **Deploy site**.

```sh
sh setup-api.sh UTILISATEUR
```

Après le premier déploiement avec « serveur » coché et la clé de sauvegarde en place : `systemctl enable --now u-fetch-backup.timer`.

**Clé de sauvegarde.** Sur votre ordinateur, pas sur le serveur : `age-keygen -o u-fetch-backup.key`. La ligne « public key » va dans `/etc/u-fetch/backup.pub` ; le fichier reste hors ligne. Sans lui, les sauvegardes sont illisibles, pour vous aussi.

## 2. Préparer GitHub (une fois)

Créer l'environnement `production` (Settings → Environments), avec votre approbation obligatoire si vous voulez confirmer chaque mise en ligne.

| Secret                                             | Contenu                                                                                                                                                                  |
| -------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `VPS_HOST`, `VPS_PORT`, `VPS_USER`, `VPS_PASSWORD` | comme pour TurboDL : adresse IP du VPS (pas le nom passé par Cloudflare), port SSH, utilisateur et mot de passe                                                          |
| `VPS_KNOWN_HOSTS` (facultatif, conseillé)          | sans lui, l'identité du serveur n'est pas vérifiée avant d'envoyer le mot de passe ; `ssh-keyscan -p <port> <adresse>`, à comparer à l'empreinte affichée sur le serveur |
| `MINISIGN_KEY`, `MINISIGN_PASSWORD`                | facultatif, pour **Release** : sans clé, les sommes ne sont pas signées ; `minisign -G` ; ajouter `minisign.pub` à ce dossier, il sert aussi à vérifier la signature     |

Le propriétaire garde la main sur chaque modification (réglages faits le 27/12/2026) :

- **Settings → Rules**, règle `main` : ni suppression, ni force push ; seul l'administrateur met `main` à jour, fusions comprises ; une demande de fusion attend l'approbation du propriétaire (`.github/CODEOWNERS`), retirée par un nouveau push. L'administrateur passe outre et peut pousser directement. Règle `branches`, pour toutes les autres sauf `release-please--*` (que le bot crée et réécrit) : seul l'administrateur en crée, en supprime ou force un push ; les autres passent par un fork. Règle `versions` : les étiquettes `v*` ne se déplacent ni ne se suppriment ; release-please peut en créer.
- **Environnement `production`** : utilisable depuis `main` et les étiquettes `v*` seulement. Les secrets `VPS_*` sont au niveau du dépôt : les recréer dans l'environnement les réserverait aux tâches qui déploient.
- **Actions** : seulement les actions de GitHub et celles des workflows (`Swatinem/rust-cache`, `anchore/sbom-action`, `googleapis/release-please-action`, `taiki-e/install-action`), à compléter avant d'en utiliser une autre ; approbation demandée avant tout workflow d'une demande de fusion externe.
- **Sécurité** : détection des secrets avec blocage au push, alertes Dependabot, signalement privé des vulnérabilités.

Dans Settings → Actions → General, autoriser GitHub Actions à créer des demandes de fusion : **Release** en a besoin. Ne pas rendre les contrôles de **Test** obligatoires sur `main` : une fusion attendrait qu'on les lance à la main.

## 3. Publier

1. **Release**, sans étiquette : ouvre ou met à jour la demande de version.
2. La relire, lancer **Test** sur sa branche, puis la fusionner.
3. **Release** de nouveau : étiquette, paquets construits et essayés, publication sur GitHub et sur le site.
4. **Deploy site**, avec cette étiquette : le site, `/app/`, `/admin/` et le serveur. Sans attendre la fin de **Release**.

Au premier déploiement, créer ensuite le compte d'administration, sur le serveur. Le mot de passe est demandé sans être affiché, le second facteur est donné une seule fois :

```sh
systemd-run --pty --quiet --uid=u-fetch --property=EnvironmentFile=/etc/u-fetch/api.env \
  /opt/u-fetch/u-fetch-api admin set --email <adresse>
```

Une étiquette posée à la main convient aussi : `git tag -a v0.1.0 -m "u-fetch 0.1.0"`, `git push origin v0.1.0`, puis **Release** avec cette étiquette. Son numéro doit être celui de `Cargo.toml`.

## 4. Revenir en arrière

- **Site** : `ssh <vps> sh -s < deploy/restore-site.sh`, ou **Deploy site** avec l'étiquette précédente, « site » seul.
- **Serveur** : automatique si la nouvelle version ne répond pas. Une base déjà migrée ne s'ouvre pas avec une version plus ancienne : il faut alors remettre aussi la copie de `/var/lib/u-fetch-previous`, ou une sauvegarde.

## 5. Restaurer une sauvegarde

À essayer une fois après l'installation, puis de temps en temps. Déchiffrer sur votre ordinateur, là où se trouve la clé :

```sh
scp root@<vps>:/var/backups/u-fetch/u-fetch-<date>.db.age .
age --decrypt --identity u-fetch-backup.key --output u-fetch.db u-fetch-<date>.db.age
sqlite3 u-fetch.db 'PRAGMA integrity_check; SELECT count(*) FROM feedback;'
```

`integrity_check` doit répondre `ok`. Pour remettre cette base en service, l'envoyer sur le serveur puis, en root :

```sh
systemctl stop u-fetch-api
rm -f /var/lib/u-fetch/u-fetch.db-wal /var/lib/u-fetch/u-fetch.db-shm
install -o u-fetch -g u-fetch -m 600 u-fetch.db /var/lib/u-fetch/u-fetch.db
systemctl start u-fetch-api && curl http://127.0.0.1:8787/api/health
```

Effacer ensuite toutes les copies déchiffrées. Une sauvegarde peut contenir un feedback supprimé depuis à la demande de son auteur : le supprimer de nouveau.

Les sauvegardes sont sur le même serveur que la base. Une copie ailleurs protège d'une panne de disque, à condition d'y appliquer aussi la limite de 30 jours.

## 6. Avant la première publication

- **Signature Windows.** Sans certificat, SmartScreen avertit à l'installation. Piste gratuite pour un projet libre : la fondation SignPath, sur dossier. Une fois le compte ouvert, `bundle.windows.signCommand` de Tauri signe l'application, `ufetch` et les installeurs pendant `cargo xtask package`.
- **Textes légaux** à faire relire, et nom du responsable à confirmer.
- **Mises à jour intégrées** : pas encore. Elles demandent une clé de signature et une première version publiée (plan 72).
