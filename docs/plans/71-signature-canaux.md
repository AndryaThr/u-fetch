# 71 : Signature, canaux de distribution et mises à jour

> Rendre l'installation digne de confiance : signature Authenticode et GPG, winget, mises à jour optionnelles, tests d'installation et de mise à jour automatisés.

**Phase :** P8 · **Dépend de :** [23](23-packaging-local.md), [69](69-release-publication.md)

## Signature
| Élément | Choix |
|---|---|
| Windows (Authenticode) | Certificat de signature de code. Piste gratuite pour un projet libre : **SignPath Foundation** ; sinon certificat payant. **Décision à prendre avant la première publication** (plan 69) |
| Linux | Paquets deb et rpm signés (clé GPG du projet) |
| Tous | Sommes SHA-256 signées par minisign (déjà en place), SBOM CycloneDX |

## Canaux
- **winget** : manifeste généré à la release.
- Plus tard : dépôt APT/RPM, Flathub.
- Canaux de version `stable` et `nightly` (déjà publiés par `package.yml`).

## Mises à jour
- Mise à jour intégrée de Tauri, **désactivée par défaut**. Activée : vérification quotidienne, rien n'est installé sans confirmation, paquets vérifiés par signature.
- Installation hors ligne d'un paquet téléchargé à la main.

## Tests automatisés
Installation, **mise à jour** depuis la version précédente et désinstallation, dans `package.yml`, sur runner Windows (NSIS, MSI) et conteneurs Debian, Ubuntu, Fedora ; les données de l'utilisateur sont conservées.

## Critères d'acceptation
- [ ] Les installeurs Windows sont signés et SmartScreen ne bloque pas l'installation.
- [ ] `winget install u-fetch` fonctionne.
- [ ] La mise à jour intégrée, une fois activée, refuse un paquet mal signé.
