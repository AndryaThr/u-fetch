# 72 : Signature, canaux de distribution et mises à jour

**Phase** P8 · **Statut** à faire (demande un certificat et une première version publiée) · **Dépend de** 24, 70

## But
Installation digne de confiance : Authenticode, paquets Linux signés, winget, mise à jour intégrée optionnelle, tests d'installation et de mise à jour.

## À faire
| Élément | Choix |
|---|---|
| Windows (Authenticode) | certificat de signature de code ; piste gratuite pour un projet libre : **SignPath Foundation**, sinon certificat payant. **Décision avant la première publication** (plan 70). Signature dans `package.yml` (`signtool` ou action SignPath), des `.exe`, `.msi` et binaires embarqués |
| Linux | deb (`dpkg-sig` ou dépôt signé) et rpm (`rpm --addsign`) signés avec la clé GPG du projet |
| Tous | `SHA256SUMS` signé minisign (plan 70), SBOM CycloneDX |
| winget | manifeste généré à la release (`wingetcreate`), PR vers `microsoft/winget-pkgs` |
| Plus tard | dépôt APT/RPM, Flathub |
| Canaux | `stable` et `nightly` (publiés par `package.yml`) |

### Mise à jour intégrée
- Plugin updater de Tauri, **désactivé par défaut** (`security.checkUpdates` false, à ajouter aux paramètres avec cette fonction). Activée : vérification quotidienne, rien n'installé sans confirmation, signature vérifiée (clé publique de l'updater embarquée ; paquet mal signé refusé).
- Point de terminaison : manifeste JSON publié sur le VPS par `package.yml` (par canal).
- Installation hors ligne d'un paquet téléchargé à la main toujours possible.

### Tests automatisés (dans `package.yml`)
Installation, **mise à jour depuis la version précédente**, désinstallation : runner Windows (NSIS, MSI), conteneurs Debian, Ubuntu, Fedora ; données utilisateur conservées. Test de refus d'un paquet mal signé par l'updater.

## Critères d'acceptation
- [ ] Les installeurs Windows sont signés et SmartScreen ne bloque pas l'installation.
- [ ] `winget install u-fetch` fonctionne.
- [ ] La mise à jour intégrée, une fois activée, refuse un paquet mal signé.

## État (26/12/2026)
- **Fait** dans `package.yml`, jamais lancé : `SHA256SUMS` signé par minisign, SBOM, essais d'installation, de mise à jour et de désinstallation (Windows, Debian, Ubuntu, Fedora).
- **winget** : la mise à jour du manifeste a été retirée de `package.yml` le 27/12/2026 ; rien n'est publié vers `microsoft/winget-pkgs`.
- **Signature Windows** : la piste retenue est SignPath Foundation, gratuite pour un projet libre, sur dossier. Rien n'est écrit dans `package.yml` avant l'ouverture du compte : une étape jamais essayée laisserait croire que les paquets sont signés.
- **Paquets Linux** : la signature minisign couvre les fichiers téléchargés. Une clé GPG n'apporte rien sans dépôt APT ou RPM, prévu plus tard.
- **Mise à jour intégrée** : pas commencée. Elle demande une paire de clés dont la moitié privée vous appartient, et une version publiée pour essayer le refus d'un paquet mal signé. Le plan 80 promet par ailleurs que l'application n'envoie rien d'elle-même : la vérification devra être un choix explicite, et rejoindre la liste des connexions du plan 75 et la page de confidentialité.
