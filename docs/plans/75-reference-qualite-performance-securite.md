# Référence : qualité, performance, sécurité

Règles transverses. Les budgets chiffrés sont dans l'[index](00-index.md#budgets-de-performance) ; le harnais est le plan 05.

## 1. Performance
- Mesuré par `cargo xtask bench` (Windows, Linux), puis en CI (plan 69). Régression > 10 % ou budget dépassé : échec.
- Machine de référence : 4 cœurs, 16 Go, SSD.
- Toute opération qui peut dépasser 16 ms : hors du thread UI. Plus de 100 ms : progression + annulation.

## 2. Stratégie de tests

| Niveau | Outils | Contenu |
|---|---|---|
| Unitaires Rust | `cargo test`, `insta` | résolution des variables, signatures d'auth (vecteurs RFC, AWS, OAuth), émetteur canonique, diff et merge |
| Propriétés | `proptest` | allers-retours IR ↔ YAML et IR ↔ chaque format ; merge idempotent et commutatif sur champs disjoints |
| Fuzzing | `cargo xtask fuzz` (mutation, sans libFuzzer) | YAML (fait), puis tous les parsers d'import, `.bru`, cURL, XML/WSDL/XSD, GraphQL, `uf://` |
| Intégration | backend de test `tests/server/` + `uf_testkit::TestServer` | chaque protocole et chaque auth de bout en bout, sans Internet |
| Compatibilité scripts | `pm-compat` (`tests/pm-compat/`) | ≥ 95 % en P2, 99 % en P6 |
| Compatibilité exécution | Newman vs `ufetch run` | mêmes requêtes émises et mêmes assertions |
| Import / export | `tests/corpus/` | plan 22 |
| UI | Vitest ; Playwright sur l'UI en mode navigateur avec `Transport` simulé | parcours principaux, régressions visuelles |
| E2E desktop | WebdriverIO + `tauri-driver` (`cargo xtask e2e`) | lancement, envoi, git, import, hors ligne |
| Installation | VM Windows (NSIS, MSI silencieux), conteneurs Debian, Ubuntu, Fedora | plan 24 |
| CLI | tests générés depuis les options ; `docs_sync` | plan 34 |
| Accessibilité | `axe-core` + audit manuel en P6 | |

## 3. Garantie hors ligne
1. Connexions sortantes autorisées, liste fermée : requêtes envoyées par l'utilisateur (dont `pm.sendRequest`, runner), opérations git distantes, flux OAuth lancés par l'utilisateur, import depuis une URL saisie, vérification de mise à jour **si activée**, LLM configuré par l'utilisateur, envoi d'un feedback par un clic sur « Envoyer » (plan 80). Rien d'autre (ni télémétrie, ni rapport de crash automatique, ni police/CDN distant, ni licence).
2. Tout est embarqué : polices, icônes, bibliothèques JS, schémas, données faker.
3. Test automatisé (`cargo xtask e2e`, puis CI) : app et CLI dans un espace réseau isolé (namespace Linux ou proxy qui journalise) ; parcours complet → zéro connexion hors du backend de test.
4. CSP stricte de la webview : `default-src 'self'`, aucune origine distante ; Preview HTML isolée.
5. Rapports de crash écrits localement seulement.

## 4. Modèle de sécurité

| Surface | Menace | Mesure |
|---|---|---|
| Scripts | exfiltration, fichiers, boucle infinie | QuickJS sans API système ; seuls `pm.sendRequest` et les bibliothèques autorisées ; timeout 10 s, mémoire 64 Mo ; contexte neuf |
| Collections importées ou clonées | scripts malveillants à l'ouverture | aucun script à l'ouverture ; mode « non approuvé » jusqu'à confirmation |
| Preview HTML | XSS, accès IPC | iframe `sandbox` sans `allow-scripts` par défaut, origine opaque, pas d'IPC |
| Visualizer | idem | iframe avec scripts, origine isolée, IPC inaccessible, `postMessage` filtré |
| IPC Tauri | abus des commandes | capabilities minimales par fenêtre ; commandes typées et validées ; aucune commande générique « lire un fichier » ou « exécuter » |
| `uf://` | lecture de fichiers arbitraires | identifiants d'exécution connus du cœur uniquement |
| Secrets | fuite (git, logs, historique) | trousseau ; scan avant commit ; masquage console/historique (« enregistrer les valeurs secrètes » désactivé par défaut) ; `age` pour le partage |
| XML | XXE, « billion laughs » | DTD et entités externes désactivées partout ; limites de profondeur et de taille ; imports WSDL sur action explicite avec liste des URL |
| TLS | interception | vérification activée par défaut ; désactivation signalée en permanence |
| Proxy de capture | CA abusée | CA par machine, clé dans le trousseau, installation seulement sur action explicite, désinstallation en un clic |
| Plugins WASM | code tiers | wasmtime ; permissions déclarées et accordées ; ni réseau ni fichiers par défaut |
| `.ufetch/` et SQLite | lecture par d'autres utilisateurs | 0600 / ACL utilisateur ; jetons chiffrés |
| Chaîne d'approvisionnement | dépendance compromise | `cargo-deny` + audit npm dans `cargo xtask check` (ajouter `cargo-audit`) ; lockfiles commités ; releases signées + SBOM |

## 5. Licence
MIT / Apache-2.0 ; DCO (`Signed-off-by`) sans CLA ; dépendances permissives uniquement (`cargo-deny` refuse GPL/AGPL dans le binaire). Pas d'édition payante.
