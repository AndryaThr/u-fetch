# 13 : Éditeur et envoi de requêtes HTTP

**Phase** P1 · **Statut** cœur, IPC et UI faits (Windows ; app lancée à vérifier) — reste le banc (plan 65) et le critère SOAP importé (plan 22) · **Dépend de** 02 (libcurl, IPC), 03, 09 (requêtes par défaut)

## But
Éditer une requête HTTP complète et l'envoyer par libcurl, surcoût < 2 ms (p50) par rapport à `curl`. Événements en flux, body lu par `uf://`, annulation immédiate.

## Réutiliser
- `bench/src/spikes/http.rs` : configuration curl (HTTP/2, timings, callback de debug).
- `apps/desktop/src-tauri/src/spike.rs` : protocole `uf://` et Channel ; `uf_core::body::LineIndex`.
- `uf_model::collection::{Request, Body, KeyValue, FormField}` ; `RequestDefaults` du plan 09.

## À construire

### Modèle (`uf-model`)
- `Request` : ajouter `settings: Option<RequestSettings>` (timeoutMs, connectTimeoutMs, followRedirects, maxRedirects, keepMethodOnRedirect, authOnRedirect, verifyTls, httpVersion, tlsMinVersion, tlsCiphers, cookieJar, removeReferer, encodeUrl). Réutiliser les champs de `RequestDefaults` (même type si possible).
- `FormField` : ajouter `contentType`.
- Méthode = chaîne libre (méthodes personnalisées : PURGE, PROPFIND…).
- `.soap.yaml` minimal : `record!` `SoapRequest { format, id, name, order, url, soapVersion: "1.1"|"1.2", action, headers, envelope (bloc |), docs }` + `Kind::Soap`. Plan 46 l'étend (WSDL, XSD). Corpus canonique + schéma.

### Requête effective (`crates/uf-core/src/request.rs`)
- `effective(collection, request_id, overrides) -> EffectiveRequest` : fusion défauts (plan 09) → collection → dossiers → requête (headers, auth, réglages). Les variables (plan 14), scripts (26) et auth (16) se brancheront ici, dans l'ordre du cycle ci-dessous.
- `implicit_headers(&EffectiveRequest) -> Vec<KeyValue>` : User-Agent, Content-Type, Content-Length, Accept-Encoding, Host (affichés grisés dans l'éditeur).

### Moteur HTTP (`crates/uf-exec/src/http.rs`)
- Un thread dédié possède un `curl::multi::Multi` ; l'API communique par canaux (`crossbeam-channel` ou `std::sync::mpsc`).
- `HttpEngine::start() -> HttpEngine` ; `send(req: ResolvedRequest, sink: impl Fn(ExecEvent)) -> ExecId` ; `cancel(ExecId)` (retire le handle du multi immédiatement).
- `ExecEvent` : `Dns`, `Connected`, `Tls`, `Headers { status, version, headers }`, `Progress { down, up }`, `Done { meta: ResponseMeta }`, `Failed(CoreError)`, `Cancelled`.
- `ResponseMeta` : statut, version HTTP, headers, taille, timings (`namelookup`, `connect`, `appconnect`, `pretransfer`, `starttransfer`, `total`), IP distante, `body: BodyRef`.
- Body : en mémoire si < `maxResponseInMemoryMb` (1 Mo), sinon fichier `.ufetch/tmp/<exec_id>.body` (ou dossier temporaire OS hors collection). `BodyStore` garde `exec_id → (Vec<u8> | PathBuf)`.
- Réutilisation des handles `Easy2` (pool) : keep-alive, session TLS, cache DNS. Aucune sérialisation JSON entre la résolution et curl. Pas de QuickJS sans script.
- Bodies : none, form-data (`curl::easy::Form`, fichiers, content-type par champ), urlencoded, raw (Content-Type selon le type), binary (lecture du fichier `src`).
- Réglages : timeout, redirections (`follow_location`, `max_redirections`, `post301/302/303`, `unrestricted_auth`), vérif TLS, version HTTP forcée, TLS min et chiffrements, pas de cookie jar, pas de Referer.
- Erreurs curl → `CoreError` (`http-timeout`, `http-dns`, `http-connect`, `http-tls`, `http-cancelled`, `http-failed { message }`) + clés Fluent.

### IPC (desktop)
- Commandes : `send(request_id, overrides) -> ExecId` (retour immédiat) + Channel d'`ExecEvent` ; `cancel(exec_id)`.
- Protocole `uf://body/{exec_id}?offset=&len=` (`register_asynchronous_uri_scheme_protocol`) : lit le `BodyStore`, jamais un chemin. Étendre la CSP si besoin (déjà `uf: http://uf.localhost`).

### UI (`packages/ui/src/request/`)
- `RequestEditor.tsx` : méthode (liste + saisie libre), URL, onglets Params / Path / Headers / Body / Auth (plan 16) / Réglages / Docs.
- `url.ts` : synchronisation params ↔ URL dans les deux sens, paramètres de chemin `:id`, encodage désactivable (fonctions pures, testées).
- Tableaux clé/valeur/description activables, édition en masse (texte `nom: valeur`), autocomplétion des headers courants, headers implicites affichés.
- Éditeurs CodeMirror 6 (`@codemirror/lang-json`, `lang-xml`, `lang-html`, `lang-javascript`). Thème `packages/ui/src/theme/codemirror.ts` dérivé des variables `--uf-*` du plan 07 (zone `editor`). Docs en Markdown.
- Vue scindée requête/réponse avec `shell/Splitter.tsx`, orientation horizontale ou verticale (action de la palette, état dans `uiState.ts`).
- Bouton Envoyer / Annuler, raccourci `Ctrl+Entrée`.

## Cycle d'un envoi
1. UI → `send` → `exec_id` immédiat.
2. Fusion collection → dossier → requête.
3. (Scripts pre-request : plan 26.)
4. Templates résolus (plan 14), puis auth appliquée (plan 16).
5. Transfert ; événements sur le Channel.
6. Body en mémoire < 1 Mo, sinon fichier.
7. (Post-response et tests : plans 26, 27.)
8. Historique asynchrone (plan 18).
9. `Done` → l'UI lit le body par `uf://`.

## Backend de test (`tests/server/src/routes/http.js`)
Echo enrichi (JSON, urlencoded, multipart résumé par champ : taille + SHA-256, binaire : taille + SHA-256), `/get`, `/post`, `/put`, `/patch`, `/delete`, `/headers`, `/redirect/:n`, `/redirect-to?url=&status=`, `/drip?bytes=&duration=&delay=`, `POST /soap/raw` (vérifie SOAPAction ou `action` du Content-Type, renvoie une enveloppe). Tests `node:test`.

## Banc
- Sous-commande `measure http` : passer par `HttpEngine` (et non plus curl brut) ; mesure `http/overhead_vs_curl_p50`, budget 1 ms dans `bench/budgets.json`.
- Frappe → affichage < 32 ms : mesure Performance API dans un test Vitest/Playwright de l'éditeur (à brancher au harnais E2E).

## Tests
- Intégration (`uf_testkit::TestServer`) : chaque type de body arrive intact (SHA-256 comparé), redirections, timeout, annulation de `/drip` (< 100 ms), HTTP/2 sur `start_https()` avec `ca_cert()`.
- Unitaires : `effective` (fusion), `implicit_headers`, `url.ts`.

## Critères d'acceptation
- [x] Chaque type de body arrive intact au backend de test (vérifié par l'echo). `every_body_type_arrives_intact` : JSON, XML, texte, HTML, JavaScript, urlencoded, form-data (fichier + SHA-256), binaire, aucun ; Windows.
- [x] Surcoût d'envoi < 2 ms au p50 par rapport à `curl` (banc `send`, plan 65). 0,75 ms sous Windows, 0,04 ms sous Linux.
- [x] L'annulation interrompt un `/drip` immédiatement. `cancel_interrupts_a_drip_immediately` (< 100 ms, Windows ; Linux à vérifier).
- [ ] Une requête SOAP brute importée de Postman s'exécute. À cocher après le plan 22 ; testé avec un `.soap.yaml` écrit à la main (`hand_written_soap_and_http_files_execute`, Windows).

## Pièges
- `curl::multi` n'est pas `Send` dans tous ses usages : tout garder sur le thread du moteur.
- Le dernier critère dépend de l'import Postman (plan 22) : le tester d'abord avec un `.soap.yaml` écrit à la main, cocher après le plan 22.
## Écarts (implémentation)
- `Request.settings` réutilise `RequestDefaults` ; ajout de `removeReferer` (et `tlsCiphers`, désormais au schéma et aux paramètres) pour couvrir les réglages listés.
- `effective(storage, root, path, item, settings)` prend le brouillon `Item` de l'UI (au lieu d'un id + overrides) ; `resolve(&EffectiveRequest, root)` produit le `ResolvedRequest` pour le moteur.
- Seuil mémoire : `maxResponseInMemoryMb` (1 Mo par défaut). Dépassement dans `%TEMP%/u-fetch/bodies-<pid>/<exec_id>.body`, hors collection ; 32 bodies conservés, 8 poignées `Easy2` remises au repos et réutilisées.
- `cookieJar` est transporté dans le modèle mais sans effet avant le jar du plan 19 ; `removeReferer` pilote `CURLOPT_AUTOREFERER`.
- Conflit (plan 12, écarts) non branché : si le fichier est modifié sur disque pendant l'édition, l'enregistrement automatique réécrit le fichier. À reprendre avec le flux git (plans 21/36).
- Onglet Auth : texte d'attente (plan 16). Réponse : vue minimale (statut, en-têtes, body brut tronqué à 1 Mo), enrichie par le plan 17.
- Docs : texte Markdown dans CodeMirror sans extension Markdown dédiée (`@codemirror/lang-markdown` embarque un motif `https://` refusé par le contrôle hors ligne de l'UI).
- `item_read` est scindé en `request_read` / `request_save` (brouillon JSON toute la requête) plutôt qu'un `ItemFile` générique.
- `ResponseMeta` ne porte pas de `body: BodyRef` : le body est désigné par l'`ExecId` (clé du `BodyStore` et de `uf://body/{exec_id}`), sa taille et `onDisk` restant dans la méta.
