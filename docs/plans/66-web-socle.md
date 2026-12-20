# 66 : Version web : socle

> **La même application dans le navigateur** : même interface, mêmes fonctions, même format de fichiers. Cœur en WASM, stockage local du navigateur, PWA hors ligne. L'agent local est le plan [67](67-web-agent.md), git le plan [68](68-web-git.md).

**Phase :** P7 · **Dépend de :** [01](01-socle-monorepo.md) (frontières posées dès P0), [65](65-stabilisation.md)

## 1. Ce que le navigateur interdit
| Limite | Effet | Réponse |
|---|---|---|
| **CORS** | Appels possibles seulement vers les API qui l'autorisent | Agent local (plan 67) ; mode direct pour les API qui autorisent CORS |
| En-têtes interdits | `Cookie`, `Host`, `Origin`, `Content-Length`… ; pas de headers au handshake WebSocket | Agent local |
| Pas de TCP brut | Ni SSH, ni MQTT sur TCP, ni gRPC natif, ni proxy | Agent local |
| TLS non maîtrisé | Ni certificat client, ni désactivation de la vérification, ni version HTTP | Agent local |
| Timings | Resource Timing partiel | Complets avec l'agent ; approximatifs et signalés en direct |
| Stockage limité | Quotas, données effaçables | `navigator.storage.persist()`, jauge, synchronisation git et export recommandés |
| Pas de trousseau | — | Coffre chiffré (§4) ou délégation à l'agent |

## 2. Architecture : une seule application
| Couche | Desktop | Web |
|---|---|---|
| UI | `packages/ui` | **Le même code**, sans modification |
| Transport | IPC Tauri | Cœur **WASM** dans un Web Worker, ou agent (HTTP + WebSocket) ; interface unique choisie au démarrage |
| Cœur | `uf-core` natif | `uf-core` en **WebAssembly** : modèle, YAML, variables, import/export, génération de code, diff et merge sémantiques, automatisations, expressions, runner |
| Requêtes | libcurl, tungstenite, tonic… | **Mode direct** (`fetch`, WebSocket, EventSource), signalé « mode navigateur : limitations » ; ou agent |
| Scripts | QuickJS natif | **QuickJS en WASM** dans un Worker, mêmes bibliothèques. **Spike au début du plan** |
| Fichiers | Système de fichiers | **OPFS**, même arborescence YAML ; sous Chromium, **vrai dossier local** (File System Access) partageable avec le desktop |
| Base locale | SQLite natif | **SQLite WASM sur OPFS**, même schéma |
| Paramètres | `settings.yaml` | **localStorage** (paramètres, état de l'UI), même schéma ; schémas de couleurs personnalisés dans IndexedDB |

## 3. Hors ligne, hébergement, confidentialité
- **PWA installable** (icônes et manifeste fournis par le plan [08](08-icones-images.md)) : un service worker met l'application en cache ; ensuite tout fonctionne hors ligne, polices comprises (même origine). Polices système seulement si `queryLocalFonts` est disponible.
- **Build local** : `yarn web:build` produit le bundle statique ; `yarn web:preview` ou `ufetch serve` (plan 67) le servent en local. Le déploiement sur le VPS et la publication du bundle viennent en fin de projet (plan [73](73-deploiement-web.md)).
- **Aucune donnée envoyée au serveur qui héberge l'app** : pas de compte, pas de télémétrie, pas de backend. CSP stricte (`connect-src` limité aux cibles choisies et à l'agent).

## 4. Secrets dans le navigateur
- **Coffre chiffré** dans IndexedDB : AES-GCM (WebCrypto), clé dérivée d'une phrase de passe (Argon2id en WASM) ; verrouillage après inactivité ; jamais synchronisé ni commité.
- Secrets d'équipe `.age` déchiffrés dans le navigateur (`age` en WASM), identité dans le coffre.
- Jetons git et OAuth soumis aux mêmes règles.

## 5. Performance
- Premier chargement interactif **< 2 s**, puis **< 500 ms** en cache. JS + WASM initial **< 2,5 Mo compressés** ; protocoles, QuickJS et éditeurs chargés à la demande.
- Mêmes listes virtualisées et même visualiseur ; gros bodies dans OPFS, lus par plages ; cœur dans un Worker.

## Critères d'acceptation
- [ ] UI web et desktop construites depuis le **même package**, sans code propre au web hors du transport.
- [ ] `pm-compat` et les tests des automatisations passent à l'identique avec QuickJS WASM.
- [ ] Le même dossier ouvert dans le desktop et dans le web (File System Access) donne les mêmes résultats de runner.
- [ ] PWA hors ligne ; aucun hôte non choisi contacté (test réseau automatisé).
