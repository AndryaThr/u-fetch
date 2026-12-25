# 72 : Signature, canaux de distribution et mises à jour

**Phase** P8 · **Statut** à faire · **Dépend de** 24, 70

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
