# 24 : Installeurs et structure d'installation (build local)

> **Cibles : Windows et Linux.** Construire en local, par une seule commande, de **vrais installeurs** : sous Windows, un dossier d'installation structuré (exécutables, bibliothèques, configuration, ressources), des raccourcis, la désinstallation et le `PATH`. La publication et les workflows GitHub viennent en fin de projet (plan [70](70-release-publication.md)).

**Phase :** P1 · **Dépend de :** [01](01-socle-monorepo.md), [08](08-icones-images.md) (icônes de l'app, images des installeurs) · **Suite :** [70 Release et publication](70-release-publication.md), [72 Signature et canaux](72-signature-canaux.md)

macOS n'est **pas une cible** : le code reste portable, mais aucun build, test ni support n'est prévu.

## 1. Build local
- `cargo xtask package` produit les artefacts de la **plateforme courante** (sous Windows : NSIS, MSI, zip portable ; sous Linux : deb, rpm, AppImage, tar.gz), dans `dist/<version>/`, avec `SHA256SUMS`.
- Les bundles reposent sur les outils de Tauri (`tauri build`), complétés par un script qui assemble la structure du §3.
- La version vient de `Cargo.toml` (une version unique pour l'app et le CLI).

## 2. Artefacts
| Plateforme | Artefact | Usage |
|---|---|---|
| Windows x64 | **`u-fetch-<version>-setup.exe`** (NSIS) | Installeur principal, par utilisateur (sans admin) ou pour la machine |
| Windows x64 | **`u-fetch-<version>.msi`** (WiX) | Déploiement en entreprise (GPO, Intune, SCCM), silencieux |
| Windows x64 | `u-fetch-<version>-windows-x64-portable.zip` | Même structure, mode portable (fichier `portable` : données dans le dossier de l'app) |
| Linux x64 | **`u-fetch_<version>_amd64.deb`**, **`u-fetch-<version>.x86_64.rpm`** | Debian/Ubuntu ; Fedora/RHEL/openSUSE |
| Linux x64 | `u-fetch-<version>-x86_64.AppImage` | Toute distribution, sans installation |
| Linux x64 | `u-fetch-<version>-linux-x64.tar.gz` | Arborescence complète pour `/opt` ou `~/.local` |

Les archives du CLI seul sont ajoutées par le plan [34](34-cli-profils.md). Linux arm64 et Flatpak : après la 1.0, selon la demande.

## 3. Structure d'installation

### Windows (`C:\Program Files\u-fetch\` ou `%LOCALAPPDATA%\Programs\u-fetch\`)
```
u-fetch\
├── u-fetch.exe                 ← application desktop
├── ufetch.exe                  ← CLI (dossier ajouté au PATH, option cochée par défaut)
├── ufetch-askpass.exe          ← assistant d'authentification git (GIT_ASKPASS)
├── lib\                        ← bibliothèques livrées (DLL éventuelles, ressources natives)
├── resources\
│   ├── locales\                ← en, fr, es
│   ├── script-libs\            ← bibliothèques du sandbox de scripts (bytecode QuickJS)
│   ├── themes\                 ← schémas de couleurs intégrés
│   ├── fonts\                  ← polices fournies (WOFF2, SIL OFL)
│   └── icons\
├── config\
│   └── settings.default.yaml   ← paramètres par défaut de l'installation (modifiables par un admin)
├── profiles\
│   └── default.profile.yaml    ← modèle de profil CLI
├── schemas\                    ← profile, settings, theme et schémas du format
├── licenses\                   ← LICENSE-MIT, LICENSE-APACHE, NOTICE, THIRD-PARTY.txt (Lucide ISC, polices OFL)
└── uninstall.exe
```
**Données de l'utilisateur**, jamais dans le dossier d'installation : `%APPDATA%\u-fetch\` (`settings.yaml`, `profiles\`, `themes\`) et `%LOCALAPPDATA%\u-fetch\` (base locale, cache, logs, rapports de crash locaux).

**L'installeur :**
- crée les raccourcis du menu Démarrer (bureau en option) ;
- associe le protocole `ufetch://` (ouvrir une collection ou une requête depuis un lien) ;
- ajoute « Ouvrir avec u-fetch » sur les dossiers (option) ;
- propose l'ajout au `PATH` ;
- installe WebView2 s'il est absent (bootstrapper, ou installeur autonome dans la variante hors ligne) ;
- s'installe en silencieux (`/S` pour NSIS, `msiexec /qn`) ;
- désinstalle proprement en **conservant les données de l'utilisateur**, sauf case cochée.

### Linux (deb, rpm, FHS)
```
/usr/bin/u-fetch                       ← lien vers /usr/lib/u-fetch/u-fetch
/usr/bin/ufetch                        ← CLI
/usr/lib/u-fetch/                      ← exécutables, bibliothèques livrées, ressources
/usr/share/u-fetch/schemas/
/usr/share/u-fetch/profiles/default.profile.yaml
/usr/share/applications/u-fetch.desktop
/usr/share/icons/hicolor/*/apps/u-fetch.png
/usr/share/doc/u-fetch/                ← licences, NOTICE
/etc/u-fetch/settings.yaml             ← paramètres par défaut du système (conffile)
```
Données de l'utilisateur (XDG) : `~/.config/u-fetch/`, `~/.local/share/u-fetch/`, `~/.cache/u-fetch/`. Dépendances : WebKitGTK 4.1, libsoup 3. Le `tar.gz` reprend l'arborescence sous un préfixe libre.

## 4. Tests d'installation en local
- `cargo xtask package --test` : installation silencieuse, lancement de l'app et du CLI, vérification de la structure installée (script), désinstallation qui conserve les données de l'utilisateur.
- Windows : sur le poste de développement ou une VM locale (NSIS et MSI). Linux : conteneurs Docker locaux Debian, Ubuntu et Fedora (deb, rpm), AppImage sur l'hôte.

## Critères d'acceptation
- [ ] `cargo xtask package` produit tous les artefacts de la plateforme courante, sous Windows et sous Linux.
- [ ] La structure installée correspond exactement au §3 (script de vérification).
- [ ] Installation silencieuse, lancement et désinstallation testés en local ; les données de l'utilisateur sont conservées.
- [ ] Installeur < 25 Mo.
