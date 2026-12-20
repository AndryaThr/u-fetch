# 23 : Génération de code

**Phase** P1 (lot 1) + lot P2 · **Statut** partiel (lot 1 fait : curl, fetch, python-requests ; lot 2 à faire) · **Dépend de** 13, 14

## But
« Copier comme… » : requête → code. Lot 1 : curl, fetch, Python requests. Lot 2 : tous les autres langages.

## À construire

### Cœur (`crates/uf-convert/src/codegen/`, portable)
- `trait CodeGen { fn id(&self) -> &'static str; fn label(&self) -> &'static str; fn generate(&self, req: &CodegenRequest, opts: &CodegenOptions) -> String; }` ; registre `codegen::all()`.
- `CodegenRequest` : méthode, URL finale, headers, body (raw, form, urlencoded, binary, GraphQL `{query, variables, operationName}`, enveloppe SOAP), auth déjà appliquée sous forme de headers/query.
- Options : variables résolues (environnement actif) ou laissées en `{{var}}` ; indentation. Valeurs secrètes (plan 15) remplacées par un marqueur `<SECRET:nom>`, jamais en clair.
- Échappement correct par langage (shell, chaînes JS, Python), testé sur des valeurs piégées (guillemets, `$`, retours à la ligne, Unicode).

### UI
- Menu contextuel « Copier comme… » sur une requête, panneau d'aperçu avec coloration (CodeMirror), choix du générateur et des options.
- Commande `codegen(request_id, generator, options) -> String`.

### Lot 1 (P1)
`curl`, `fetch` (JavaScript), `python-requests`.

### Lot 2 (P2)
wget, HTTPie, PowerShell (`Invoke-RestMethod`), axios, Node `http`, Python httpx, Go `net/http`, Java (OkHttp, HttpClient), C# (HttpClient, RestSharp), PHP (Guzzle, cURL), Ruby (`Net::HTTP`), Rust (reqwest), Swift (URLSession), Kotlin (OkHttp), Dart (http), C (libcurl) ; GraphQL : Apollo Client, urql, Python gql. Générateurs SOAP (zeep, JAX-WS, WCF, SoapClient) : plan 46.

## Tests
- Snapshots (`insta`) par générateur sur un jeu de requêtes types.
- Exécution : le code généré est lancé contre le backend de test (curl en P1 ; lot 2 : chaque langage installé, sinon test ignoré avec avertissement) et la requête reçue (`/__admin/log`) est comparée à celle d'u-fetch.
- Aucun secret en clair dans les sorties (valeur secrète injectée, recherchée dans le texte).

## Critères d'acceptation

### Lot 1 (P1)
- [x] Le code curl généré, exécuté contre le backend de test, produit la même requête que u-fetch (journal comparé). Test d'exécution `uf-convert/tests/codegen.rs` (méthode, query, en-têtes, body).

### Lot 2 (P2)
- [ ] Lot 2 : test d'exécution pour chaque langage installé sur le poste (les autres sont ignorés avec un avertissement, puis couverts par la CI, plan 69).

### Tous lots
- [x] Aucun secret en clair dans le code généré. `CodegenOptions.secrets` remplace chaque valeur par `<SECRET:nom>` (testé).
## Écarts (implémentation, lot 1)
- `uf-convert::codegen` : `CodegenRequest` (méthode, URL, en-têtes, body texte/fichier/formulaire), `CodegenOptions.secrets`, trait `CodeGen`, registre `all/get/ids/generate`.
- Générateurs : `curl` (échappement shell POSIX, `--data-raw`, `--data-binary`, `-F`), `fetch` et `python-requests`. `codegen_request(&ResolvedRequest)` vit dans `uf-core::request` (auth et variables déjà résolues, en-têtes implicites inclus).
- `codegen` IPC : calcule la requête résolue, convertit le body (texte lossy pour les octets non UTF-8), masque les secrets connus du résolveur. UI : bouton « Copier comme… » dans l'éditeur, dialogue avec choix du générateur, aperçu et copie presse-papiers.
- Le code généré ne couvre du body formulaire que valeur/fichier + type ; les options « laisser les variables » ne sont pas exposées (toujours résolu). Le lot 2 (wget, HTTPie, PowerShell, axios, Go, Java, etc. et Apollo/urql/gql) n'est pas commencé.
- Test d'exécution : `curl.exe` (Windows) / `curl` lancé sur l'argument list du générateur, journal `/__admin/log` comparé. Le timeout Vitest global passe à 15 s pour la contention du check parallèle.
