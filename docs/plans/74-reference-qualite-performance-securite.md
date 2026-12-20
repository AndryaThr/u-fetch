# Référence : qualité, performance, sécurité

> Règles transverses qui s'appliquent à tous les plans. Le harnais de mesure est le plan [05](05-banc-performance.md).

## 1. Budgets de performance

Mesurés par `cargo xtask bench` sur le poste du développeur (Windows, Linux), puis à chaque PR une fois la CI en place (plan [68](68-ci-github.md)). Une **régression de plus de 10 %** ou un **dépassement de budget** bloque le merge.
Machine de référence pour les valeurs absolues : 4 cœurs, 16 Go de RAM, SSD.

| Mesure | Budget | Phase | Méthode |
|---|---|---|---|
| Démarrage à froid jusqu'à l'UI interactive (workspace de 1 000 requêtes) | **< 500 ms** | P1 | Horodatage depuis le lancement du process jusqu'à l'événement `ui-ready` émis par l'UI |
| Démarrage à chaud (cache d'index valide) | **< 300 ms** | P1 | Idem |
| RAM au repos (process principal + webview), 1 000 requêtes, 5 onglets | **< 120 Mo** | P1 | Somme des RSS de l'arbre de process après 30 s |
| Ouverture d'un workspace de 10 000 requêtes (sans cache) | **< 1 s** | P1 | Banc `criterion` sur `uf-store` + mesure de bout en bout |
| Surcoût d'envoi par rapport à `curl` CLI (requête sans script, serveur local) | **< 1 ms** (p50) | P1 | Banc comparatif sur 10 000 requêtes |
| Frappe dans l'éditeur jusqu'à l'affichage | **< 16 ms** | P1 | Instrumentation Performance API |
| Réponse JSON de 500 Mo | UI fluide (60 fps au défilement), RAM < +100 Mo | P1 | Test E2E + profilage mémoire |
| Exécution d'un script pre-request simple | **< 2 ms** | P2 | Banc `uf-script` |
| Runner : 1 000 requêtes avec tests (serveur local) | **< 3 s** | P2 | `ufetch run` sur la collection de banc |
| Historique git avec graphe, dépôt de 100 000 commits | premier écran **< 300 ms**, défilement à 60 fps | P1 | Dépôt de banc généré + mesure E2E |
| Automatisation : précision du délai entre deux requêtes | écart **< 20 ms** | P2 | Horodatage côté serveur de test |
| Automatisation : export paginé de 1 million d'éléments (JSONL/CSV) | mémoire constante, **< +50 Mo** | P2 | Profilage mémoire du CLI |
| Journal temps réel : 100 000 messages WebSocket à haut débit | UI à 60 fps, mémoire constante, aucune perte dans l'archive | P3 | `/ws/flood` du backend de test + profilage |
| Binaire CLI `ufetch` | **< 20 Mo** | P2 | Taille de l'artefact |
| Installeur de l'app | **< 25 Mo** | P1 | Taille de l'artefact |
| Mock local | **> 20 000 req/s** | P4 | `oha` contre `ufetch mock` |
| Moteur de charge | **> 20 000 req/s**, écart < 10 % avec `oha` | P5 | Comparatif |

**Règle de conception :** toute opération qui peut dépasser 16 ms passe hors du thread UI ; toute opération qui peut dépasser 100 ms affiche une progression et peut être annulée.

## 2. Stratégie de tests

| Niveau | Outils | Contenu |
|---|---|---|
| Unitaires Rust | `cargo test`, `insta` (snapshots) | Résolution des variables, signatures d'auth (vecteurs de test officiels RFC, AWS, OAuth), émetteur canonique, diff et merge sémantiques |
| Propriétés | `proptest` | Allers-retours IR ↔ YAML et IR ↔ chaque format ; le merge est idempotent et commutatif sur des champs disjoints |
| Fuzzing | `cargo-fuzz` | Tous les parsers d'import, parser YAML, parser `.bru`, parser cURL, parsers XML, WSDL et XSD, parser GraphQL, protocole `uf://` |
| Intégration | [Backend de test](04-backend-de-test.md) Node.js dans `tests/server/`, complété à chaque phase (echo, auth, OAuth, pagination, pannes injectées, journal des requêtes, puis WS, gRPC, MQTT, SSE, Socket.IO, GraphQL, LLM et MCP factices) | Chaque protocole et chaque auth de bout en bout, sans aucun accès Internet |
| Compatibilité des scripts | Suite `pm-compat` | Des centaines de scripts réels (Postman docs, collections publiques, cas limites) avec leur résultat attendu. Objectif ≥ 95 % en P2, puis 99 % |
| Compatibilité de l'exécution | Test comparatif **Newman vs `ufetch run`** | Mêmes requêtes émises (capturées par le serveur de test) et mêmes résultats d'assertions |
| Import / export | Corpus `tests/corpus/` | Plan [21](21-import-export-socle.md) |
| UI | Vitest (composants) ; Playwright sur l'UI en mode navigateur avec IPC simulée | Parcours principaux, régressions visuelles |
| E2E desktop | WebdriverIO + `tauri-driver` (Windows, Linux) | Lancement, envoi, git, import |
| Installation | VM Windows (NSIS et MSI silencieux) et conteneurs Debian, Ubuntu, Fedora | Installation, lancement, désinstallation, structure installée (plan [23](23-packaging-local.md)) |
| CLI | Tests générés depuis la liste des options : options ⇔ profil JSON ⇔ profil YAML ; test `docs_sync` | Plan [33](33-cli-profils.md) |
| Performance | Bancs `criterion` + harnais E2E de [§1](#1-budgets-de-performance) | `cargo xtask bench`, puis CI ||
| Accessibilité | `axe-core` dans Playwright + audit manuel en P6 | |

## 3. Garantie hors ligne

1. **Liste exhaustive des connexions sortantes autorisées :** requêtes envoyées par l'utilisateur (dont `pm.sendRequest` et le runner), opérations git distantes, flux OAuth lancés par l'utilisateur, import depuis une URL saisie, vérification de mise à jour **si l'utilisateur l'a activée**, LLM configuré par l'utilisateur. Rien d'autre : pas de télémétrie, de rapport de crash automatique, de polices ou de CDN distants, ni de vérification de licence.
2. **Tous les assets sont embarqués :** polices (WOFF2), icônes (Lucide, SVG en ligne), bibliothèques JS, schémas JSON, données faker.
3. **Test automatisé (`cargo xtask e2e`, puis CI) :** l'app et le CLI tournent dans un espace réseau isolé (namespace Linux, proxy qui journalise tout). Un parcours complet (démarrage, ouverture, édition, envoi vers le serveur local, commit local) doit produire **zéro connexion** hors du serveur de test. Toute connexion inattendue fait échouer le job.
4. **CSP stricte de la webview :** `default-src 'self'`, aucune origine distante ; Preview HTML isolée (voir §4).
5. Les rapports de crash sont écrits **localement**. L'utilisateur peut les joindre manuellement à un ticket.

## 4. Modèle de sécurité

| Surface | Menace | Mesure |
|---|---|---|
| Scripts utilisateur ou importés | Exfiltration, accès aux fichiers, boucle infinie | QuickJS sans API système ; seuls `pm.sendRequest` et les bibliothèques autorisées sont exposés ; timeout (défaut 10 s) et limite mémoire (défaut 64 Mo) par exécution ; contexte neuf à chaque fois |
| Collections importées ou clonées (code non fiable) | Scripts malveillants exécutés à l'ouverture | **Aucun script n'est exécuté à l'ouverture.** Un workspace inconnu s'ouvre en mode « non approuvé » : scripts désactivés jusqu'à confirmation explicite, comme dans VS Code |
| Preview HTML d'une réponse | XSS, accès à l'IPC Tauri | iframe `sandbox` sans `allow-scripts` par défaut (option par onglet), origine opaque, aucun accès à l'IPC |
| Visualizer `pm.visualizer` | Idem | iframe sandboxée avec scripts autorisés mais **origine isolée et IPC inaccessible** ; communication limitée à `postMessage` filtré |
| IPC Tauri | Abus des commandes depuis l'UI compromise | Capabilities minimales par fenêtre ; commandes typées et validées côté Rust ; aucune commande générique « lire un fichier » ou « exécuter » |
| Protocole `uf://` | Lecture de fichiers arbitraires | Ne sert que des identifiants d'exécution connus du cœur, jamais de chemin |
| Secrets | Fuite dans git, les logs ou l'historique | Trousseau de l'OS ; scan avant commit ; masquage dans la console et l'historique (option « enregistrer les valeurs secrètes » désactivée par défaut) ; `age` pour le partage |
| XML (réponses, SOAP, WSDL, XSD, imports SoapUI) | XXE (lecture de fichiers locaux, requêtes cachées), « billion laughs » | DTD et entités externes **désactivées** dans tous les parsers XML ; limites de profondeur et de taille ; un WSDL n'importe d'autres fichiers que sur action explicite, et la liste des URL résolues est affichée |
| TLS | Interception non voulue | Vérification activée par défaut ; désactivation par requête signalée visuellement en permanence |
| Proxy de capture | CA abusée | CA générée par machine, clé privée dans le trousseau, installation dans le magasin système **uniquement sur action explicite**, désinstallation en un clic |
| Plugins WASM | Code tiers | Sandbox wasmtime ; permissions déclarées et accordées par l'utilisateur ; aucun accès réseau ni fichiers par défaut |
| Fichiers `.ufetch/` et SQLite | Lecture par d'autres utilisateurs | Permissions restrictives (0600 / ACL utilisateur) ; jetons chiffrés |
| Chaîne d'approvisionnement | Dépendance compromise | `cargo-deny` + `cargo-audit` + `npm audit` dans `cargo xtask check` ; lockfiles commités ; builds reproductibles visés ; releases signées + SBOM (CycloneDX) |

## 5. Distribution et mises à jour

- Artefacts et structure d'installation : plan [23](23-packaging-local.md) ; workflows de release et publication : plan [69](69-release-publication.md).
- Signature, canaux stable/bêta/nightly, mise à jour intégrée (désactivée par défaut), SBOM : plan [71](71-signature-canaux.md).
## 6. Licence et gouvernance

- Code : **double licence MIT / Apache-2.0** (usage commercial libre, compatible avec l'écosystème Rust).
- Pas d'édition payante. Si un financement est nécessaire : dons et sponsoring, sans fonctionnalité réservée.
- Contributions sous DCO (`Signed-off-by`), sans CLA.
- Dépendances : licences permissives uniquement ; `cargo-deny` refuse les licences GPL/AGPL dans le binaire.

> **À valider avec le porteur du projet :** une licence copyleft (MPL-2.0 ou AGPL) protégerait mieux contre un fork fermé, au prix d'une adoption moins large en entreprise. Le choix actuel privilégie l'adoption.
