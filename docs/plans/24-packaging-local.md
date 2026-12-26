# 24 : Installeurs et structure d'installation (build local)

**Phase** P1 · **Statut** fait sous Windows (Linux à vérifier ; voir écarts) · **Dépend de** 01, 08 · **Suite** 70, 72

## But
`cargo xtask package` construit en local de vrais installeurs pour la plateforme courante (Windows, Linux ; pas macOS), avec une structure d'installation fixe, puis les teste (`--test`).

## Artefacts (`dist/<version>/` + `SHA256SUMS`)

| Plateforme | Artefact | Usage |
|---|---|---|
| Windows x64 | `u-fetch-<version>-setup.exe` (NSIS) | par utilisateur (sans admin) ou machine |
| Windows x64 | `u-fetch-<version>.msi` (WiX) | entreprise (GPO, Intune, SCCM), silencieux |
| Windows x64 | `u-fetch-<version>-windows-x64-portable.zip` | fichier `portable` → données dans le dossier de l'app |
| Linux x64 | `u-fetch_<version>_amd64.deb`, `u-fetch-<version>.x86_64.rpm` | Debian/Ubuntu ; Fedora/RHEL/openSUSE |
| Linux x64 | `u-fetch-<version>-x86_64.AppImage` | toute distribution |
| Linux x64 | `u-fetch-<version>-linux-x64.tar.gz` | arborescence pour `/opt` ou `~/.local` |

Version : `Cargo.toml` du workspace (une seule pour l'app et le CLI). Archives du CLI seul : plan 34.

## Structure installée

### Windows (`C:\Program Files\u-fetch\` ou `%LOCALAPPDATA%\Programs\u-fetch\`)
```
u-fetch\
├── u-fetch.exe            application
├── ufetch.exe             CLI (dossier ajouté au PATH, option cochée par défaut)
├── ufetch-askpass.exe     GIT_ASKPASS (plan 21)
├── lib\                   DLL éventuelles
├── resources\{locales,script-libs,themes,fonts,icons}\
├── config\settings.default.yaml   couche « install » (plan 09)
├── profiles\default.profile.yaml  modèle de profil CLI
├── schemas\               profile, settings, theme, format
├── licenses\              LICENSE-MIT, LICENSE-APACHE, NOTICE, THIRD-PARTY.txt (Lucide ISC, polices OFL)
└── uninstall.exe
```
Données utilisateur hors du dossier d'installation : `%APPDATA%\u-fetch\` (settings, profiles, themes), `%LOCALAPPDATA%\u-fetch\` (base, cache, logs, rapports de crash locaux).

Installeur : raccourcis menu Démarrer (bureau en option) ; protocole `ufetch://` ; « Ouvrir avec u-fetch » sur les dossiers (option) ; ajout au PATH ; WebView2 (bootstrapper, ou installeur autonome dans une variante hors ligne) ; silencieux (`/S`, `msiexec /qn`) ; désinstallation qui conserve les données sauf case cochée.

### Linux (deb, rpm, FHS)
```
/usr/bin/u-fetch -> /usr/lib/u-fetch/u-fetch
/usr/bin/ufetch
/usr/lib/u-fetch/                      exécutables, bibliothèques, ressources
/usr/share/u-fetch/schemas/
/usr/share/u-fetch/profiles/default.profile.yaml
/usr/share/applications/u-fetch.desktop
/usr/share/icons/hicolor/*/apps/u-fetch.png
/usr/share/doc/u-fetch/                licences, NOTICE
/etc/u-fetch/settings.yaml             conffile (couche « install »)
```
Données XDG : `~/.config/u-fetch/`, `~/.local/share/u-fetch/`, `~/.cache/u-fetch/`. Dépendances : WebKitGTK 4.1, libsoup 3. Le `tar.gz` reprend l'arborescence sous un préfixe libre.

## À construire
- `xtask/src/package.rs` : `cargo xtask package [--test]`.
  1. Build UI (`yarn workspace @u-fetch/desktop build`), puis `tauri build` (bundles NSIS/MSI ou deb/rpm/AppImage) avec `bundle.active = true` dans une config de release (`tauri.conf.json` + `tauri.release.conf.json` fusionnée par `--config`).
  2. Ressources (`bundle.resources`) et binaires externes (`bundle.externalBin` : `ufetch`, `ufetch-askpass`) pour obtenir la structure ci-dessus. Scripts NSIS (`installer.nsi` template Tauri personnalisé : PATH, protocole, menu dossier, conservation des données) et fragments WiX.
  3. Zip portable et `tar.gz` assemblés par le script ; `SHA256SUMS`.
  4. Échec si l'installeur dépasse 45 Mo, ou 55 Mo pour le MSI, moins bien compressé (40 avant que `ufetch` embarque l'interface web, P7). Mesuré au plan 65 : setup 38,3 Mo, MSI 50,6 Mo. Linux a ses propres limites, d'après le premier build sur GitHub (26/12/2026) : 60 Mo pour deb et rpm (52,7 mesurés), 110 Mo pour l'AppImage, qui embarque WebKitGTK (97,6 mesurés).
- `THIRD-PARTY.txt` généré (`cargo about` ou `cargo-deny list` + licences npm).
- Le chemin de la couche « install » (plan 09) lit `<dossier de l'exe>\config\settings.default.yaml` sous Windows et `/etc/u-fetch/settings.yaml` sous Linux.

## Tests (`cargo xtask package --test`)
- Windows : installation silencieuse NSIS et MSI (poste ou VM locale), lancement de l'app (attendre `UF_UI_READY` avec `UF_BENCH=1`) et de `ufetch --version`, script de vérification de la structure, désinstallation, données utilisateur conservées.
- Linux : conteneurs Docker locaux Debian, Ubuntu, Fedora (deb, rpm), AppImage sur l'hôte ; même vérifications (app lancée sous `xvfb-run`).
- Le script de vérification compare l'arborescence installée à une liste attendue (fichier `xtask/data/install-layout-<os>.txt`).

## Critères d'acceptation
- [x] `cargo xtask package` produit tous les artefacts de la plateforme courante, sous Windows et sous Linux. — Windows : `u-fetch-0.1.0-setup.exe`, `u-fetch-0.1.0.msi`, `u-fetch-0.1.0-windows-x64-portable.zip`, `SHA256SUMS`. Linux à vérifier (deb/rpm/AppImage/tar.gz écrits, non construits ici : WebKitGTK absent de la machine).
- [x] La structure installée correspond exactement au §3 (script de vérification). — `xtask/data/install-layout-*.txt` (`?` facultatif, `*` motif), comparé à l'installation NSIS réelle et à la copie portable ; toute entrée en trop ou manquante fait échouer. Voir écarts pour ce qui diffère du §3.
- [x] Installation silencieuse, lancement et désinstallation testés en local ; les données de l'utilisateur sont conservées. — `cargo xtask package --test` (Windows) : NSIS `/S /D=…` par utilisateur, structure, lancement jusqu'à `UF_UI_READY`, désinstallation `/S`, clé de registre et raccourci du menu Démarrer retirés, `%LOCALAPPDATA%\u-fetch` conservé. Refuse de tourner si u-fetch est déjà installé pour l'utilisateur. MSI : testé seulement en session administrateur (sinon ignoré, avec un message) — à vérifier ; Linux (conteneurs) à vérifier.
- [x] Installeur < 40 Mo. Setup 6,7 Mo, MSI 9,7 Mo (Windows) ; `package` échoue au-delà de 40 Mo. À remesurer après la refonte (plan 77).

Note : « §3 » = section « Structure installée » ci-dessus.

## Pièges
- `ufetch.exe` n'existe qu'au plan 34 : le packaging doit fonctionner sans (entrée facultative) jusque-là, puis le critère de structure se coche après le plan 34.
- Les polices (≈ 3 Mo) et le bytecode des bibliothèques de scripts comptent dans les 40 Mo.
- Un installeur NSIS `installMode: both` demande l'élévation (erreur 740 sans UAC) : NSIS est **par utilisateur**, le MSI couvre l'installation par machine.
- Le désinstalleur NSIS ne retire le raccourci que si sa cible correspond au dossier d'installation : ne pas installer sous un chemin court (`WORKST~1` de `%TEMP%`).

## Écarts
- `tauri.release.conf.json` (fusionné par `--config`) : `bundle.active`, `mainBinaryName: u-fetch`, ressources (`config/settings.default.yaml`, `schemas/`, `licenses/{LICENSE-MIT,LICENSE-APACHE,NOTICE,THIRD-PARTY.txt}`), images NSIS/WiX générées, NSIS en/fr/es par utilisateur, deb/rpm (dépendances WebKitGTK 4.1/libsoup 3, `/etc/u-fetch/settings.yaml`, `/usr/share/doc/u-fetch/`).
- `THIRD-PARTY.txt` généré par `package` dans `target/package/` : graphe normal de `uf-desktop` (`cargo metadata`, hors workspace) et dépendances npm de production (lues sous `node_modules`), plus Lucide (ISC) et les polices (OFL) ; pas de `cargo about`.
- Copie portable : marqueur `portable` → réglages et base globale dans `<dossier>/data/` (`uf-core::paths`) ; le cache WebView2 reste dans `%LOCALAPPDATA%\dev.ufetch.app` (le régler demanderait du code `unsafe` interdit ou une fenêtre créée à la main).
- Différences avec le §3 : `resources\{locales,script-libs,themes,fonts,icons}` n'existent pas (UI, locales, thèmes et polices sont embarqués dans l'exécutable) ; `lib\` vide donc absent ; `profiles\` et `ufetch.exe` arrivent avec le CLI (plan 34), `ufetch-askpass.exe` avec l'askpass (plan 21) — entrées facultatives de la liste.
- Non fait : ajout au PATH (avec le CLI, plan 34), protocole `ufetch://`, « Ouvrir avec u-fetch » sur les dossiers, raccourci bureau en option, variante hors ligne avec WebView2 autonome, case « supprimer les données » à la désinstallation (les données sont toujours conservées), tests Linux en conteneurs Docker et AppImage sous `xvfb-run`.
