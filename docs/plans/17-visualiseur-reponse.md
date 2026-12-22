# 17 : Visualiseur de réponse

**Phase** P1 · **Statut** fait pour ses critères (mesures 500 Mo : plan 65 ; jq, exemples et déchargement des onglets : voir Écarts) · **Dépend de** 02 (spike gros bodies, IPC), 13

## But
Afficher toute réponse, jusqu'à plusieurs centaines de Mo, sans geler : Pretty, Raw, Preview, Hex, headers, cookies, timings ; JSONPath, jq et vue tableau calculés dans le cœur.

## Réutiliser
- `crates/uf-core/src/body.rs` : `LineIndex` (index creux, `STRIDE = 256`, `build`, `read(start, count)`).
- `apps/desktop/src-tauri/src/spike.rs` + `apps/desktop/src/spike.ts` : protocole `uf://` par fenêtres de lignes, visualiseur virtuel (défilement mis à l'échelle au-delà de 8 M px). Les reprendre proprement dans le code livré, puis supprimer la feature `spike`.
- `BodyStore` et `uf://body/{exec_id}` du plan 13.

## À construire

### Cœur (`crates/uf-core/src/response/`)
- Décompression gzip, deflate, brotli (option libcurl `accept_encoding("")` ou décodage en flux `flate2`/`brotli` pour garder aussi la taille compressée).
- Body > 1 Mo sur disque, lecture par mmap (`memmap2`) ; `LineIndex` construit en tâche de fond.
- JSON reformaté **en flux** (sans arbre complet) : tokenizer en flux qui écrit une version indentée dans un fichier voisin + son `LineIndex`.
- `find(exec_id, query, regex) -> Channel<Position>`, `jsonpath(exec_id, expr)` (crate `serde_json_path` sur flux découpé ou implémentation en flux pour les chemins simples), `jq(exec_id, expr)` (crate `jaq-core`). Résultats envoyés au fil de l'eau, annulables.
- Vue tableau : détecte un tableau d'objets (racine ou chemin), `table_page(exec_id, path, offset, limit) -> { columns, rows }`.
- Enregistrer la réponse : `save_body(exec_id, path)` (dialogue côté UI) ; `save_as_example(exec_id, request_id, name)` → fichier `<requête>.examples/<slug>.yaml` (plan 03).
- Décharger les réponses des onglets inactifs au-delà de N (`responses.keepInMemory`), relues depuis l'historique (plan 18).

### UI (`packages/ui/src/response/`)
- `Pretty` : CodeMirror jusqu'au seuil `responses.virtualViewerThresholdMb` (5 Mo), repli de blocs.
- `VirtualViewer` (> 5 Mo) : seules les lignes visibles demandées par `uf://` et colorées côté UI.
- `Raw` : octets reçus + trace de la callback de debug (requête et réponse brutes).
- `Preview` : iframe `sandbox=""` (sans `allow-scripts`, option par onglet), `srcdoc` ou URL `uf://` d'origine opaque, jamais d'accès à l'IPC ; images ; PDF.
- `Hex` virtualisé ; `Headers` ; `Cookies` reçus ; statut, tailles (headers, body compressé et décompressé), durée ; `Timings` en cascade (DNS, TCP, TLS, TTFB, téléchargement).

### Mémoire de la webview (spike : +110 à +150 Mo pour un budget de +200 Mo, donc dans le budget)
Pistes à mesurer dans l'ordre : fenêtres plus grandes (≥ 1 024 lignes) et regroupement des requêtes ; préchargement d'une seule fenêtre de chaque côté ; livraison par Channel au lieu de `fetch` ; réutilisation des nœuds DOM ; mesure sur un défilement réaliste (pas un balayage complet de 8 s).

## Backend de test (`tests/server/src/routes/content.js`)
`/gzip`, `/deflate`, `/brotli`, `/html`, `/xml`, `/image/png`, `/pdf` (+ `/json/large` existe). Tests `node:test`.

## Banc
- `body/index_500mb`, `body/read_window` existent. Ajouter `response/jsonpath_first_result` (temps jusqu'au premier résultat sur 500 Mo).
- Défilement 30 fps et RAM webview < +200 Mo : mesure E2E (Performance API + RSS de l'arbre de process), dans `measure.rs`.

## Tests
- Sécurité Preview : un HTML contenant `<script>` qui tente `window.__TAURI__`/`fetch("ipc://…")` ne s'exécute pas (test Vitest sur l'attribut `sandbox` + test E2E).
- Décompression des trois codages ; tailles compressée/décompressée.
- JSONPath/jq : résultats corrects sur petit fichier, premiers résultats rapides sur gros fichier.

## Critères d'acceptation
- [ ] Réponse JSON de 500 Mo : défilement à 30 fps, RAM de l'UI < +200 Mo (banc). `VirtualViewer` livré (fenêtres de 1 024 lignes, 8 fenêtres max en mémoire) ; perf : plan 65.
- [ ] Un filtre JSONPath sur 500 Mo renvoie ses premiers résultats sans geler l'UI. `response_jsonpath`/`response_table` sont asynchrones (hors du thread de l'UI) ; ils lisent encore tout le body en mémoire : JSONPath en flux et mesure 500 Mo, perf : plan 65.
- [x] La Preview HTML n'exécute aucun script par défaut et n'accède pas à l'IPC (test de sécurité). Iframe avec `sandbox=""`, `srcdoc`, testée en Vitest.
## Écarts (implémentation)
- Vues livrées : Pretty (JSON indenté côté UI), Raw, Hex, Preview (`<iframe sandbox="">`), Headers, Cookies (`Set-Cookie`) et Timings (dns, tcp, tls, premier octet, total).
- Filtre JSONPath via `uf-core::response::jsonpath` (`serde_json_path`) et `response_table` pour une page de tableau (union des colonnes, page de 100 lignes) ; commandes IPC `response_jsonpath` / `response_table`.
- Décompression gzip, deflate (zlib, repli deflate brut) et brotli faite par `uf-exec` (`flate2`, `brotli`) après le transfert ; `ResponseMeta.size` est la taille décompressée et `compressedSize` la taille sur le fil. `decompress: false` n'annonce plus d'encodage et ne décode pas.
- Backend : routes `/gzip`, `/deflate`, `/brotli`, `/html`, `/xml`, `/image/png`, `/pdf` et tests node ; décompression vérifiée par un test libcurl.
- Gros bodies (au-delà de `response.virtualThresholdMb`, 5 Mo) : `uf_core::body::pretty_json_stream` reformate le JSON en flux (mémoire constante, sans arbre ; identique à `serde_json::to_string_pretty` sur les tests), `LineViews` écrit la vue (reformatée ou brute) dans un fichier temporaire du process, construit son `LineIndex` et en garde 8 au plus ; commande `response_lines`, lignes lues par `uf://localhost/lines/{id}?start=&count=&pretty=`. UI : `VirtualViewer` (lignes visibles seulement, numéros de ligne, défilement mis à l'échelle au-delà de 8 M px) pour Pretty et Raw ; Hex et Preview restent sur la première tranche de 1 Mo avec l'avertissement de troncature.
- `response_save` : body copié en flux dans un fichier choisi (bouton « Enregistrer la réponse »).
- Reste : CodeMirror et repli de blocs pour Pretty < 5 Mo, `find` en canal annulable, `jq` (jaq-core), `save_as_example`, déchargement des réponses des onglets inactifs, mmap. La feature `spike` du desktop est gardée : c'est le seul harnais E2E de mesure (RSS de l'arbre de process, fps) en attendant `measure.rs` au plan 65.
- Preview : texte/HTML dans `srcdoc` ; les images et PDF ne sont pas encore rendus dans le visualiseur. La sécurité (scripts désactivés, pas d'accès IPC) est couverte par le test d'attribut `sandbox` ; le test E2E reste à faire.
- Le banc `response/jsonpath_first_result` et les mesures 30 fps / RAM restent à ajouter (plan 65).
