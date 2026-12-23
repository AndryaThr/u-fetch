# 23 : Génération de code

**Phase** P1 (lot 1) + lot P2 · **Statut** fait (lots 1 et 2) · **Dépend de** 13, 14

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
- [x] Lot 2 : test d'exécution pour chaque langage installé sur le poste (les autres sont ignorés avec un avertissement, puis couverts par la CI, plan 69). `crates/uf-convert/tests/codegen_exec.rs` ; exécutés sur Windows le 23/12/2026 : curl, PowerShell 5.1, Node (fetch, node-http), Python (requests, httpx, gql), Java HttpClient, Java OkHttp, C# HttpClient, C# RestSharp, Rust reqwest (avec les dépendances récupérées pour la vérification : jars OkHttp, paquet NuGet RestSharp, crates reqwest/tokio). Les autres affichent un avertissement et ne font rien (runtime ou bibliothèque absents).

### Tous lots
- [x] Aucun secret en clair dans le code généré. `CodegenOptions.secrets` remplace chaque valeur par `<SECRET:nom>` (testé).
## Écarts (implémentation, lot 1)
- `uf-convert::codegen` : `CodegenRequest` (méthode, URL, en-têtes, body texte/fichier/formulaire), `CodegenOptions.secrets`, trait `CodeGen`, registre `all/get/ids/generate`.
- Générateurs : `curl` (échappement shell POSIX, `--data-raw`, `--data-binary`, `-F`), `fetch` et `python-requests`. `codegen_request(&ResolvedRequest)` vit dans `uf-core::request` (auth et variables déjà résolues, en-têtes implicites inclus).
- `codegen` IPC : calcule la requête résolue, convertit le body (texte lossy pour les octets non UTF-8), masque les secrets connus du résolveur. UI : bouton « Copier comme… » dans l'éditeur, dialogue avec choix du générateur, aperçu et copie presse-papiers.
- Body formulaire : valeur ou fichier, type de partie facultatif.
- Options exposées au lot 2 (ci-dessous) : indentation et variables laissées.
- Test d'exécution : `curl.exe` (Windows) / `curl` lancé sur l'argument list du générateur, journal `/__admin/log` comparé. Le timeout Vitest global passe à 15 s pour la contention du check parallèle.

## Écarts (implémentation, lot 2)
- Module découpé en `codegen/{mod,shell,web,python,jvm,dynamic,native}.rs` ; API publique inchangée (`all/get/ids/generate/curl_args`, types `CodegenRequest/Header/Part/Body/Options`).
- 25 générateurs : les 3 du lot 1 et 22 du lot 2 — `wget`, `httpie`, `powershell`, `axios`, `node-http`, `python-httpx`, `go`, `java-okhttp`, `java-httpclient`, `csharp-httpclient`, `csharp-restsharp`, `php-guzzle`, `php-curl`, `ruby`, `rust-reqwest`, `swift`, `kotlin-okhttp`, `dart-http`, `c-curl`, `graphql-apollo`, `graphql-urql`, `graphql-gql`.
- Options : `CodegenOptions { secrets, indent, keep_variables }` (indent 2 par défaut). IPC `codegen(…, codegen_options?)` avec `indent` et `variables = "resolved" | "placeholders"` ; `codegen_generators()` renvoie les ids du registre. L'UI charge la liste depuis le registre (plus de liste en dur), propose indentation (2/4/8) et variables, garde l'aperçu `<pre>` et la copie ; le bouton de l'éditeur existant tient lieu de menu contextuel. La coloration CodeMirror de l'aperçu reste à faire (hors de ce lot).
- Variables laissées : `uf_core::request::codegen_request_unrendered` applique les paramètres de requête sans encoder `{{…}}` et désactive `encode_url` ; les valeurs secrètes ne sont pas rendues. Limite : dans ce mode l'URL n'est plus encodée (espaces et non-ASCII restent bruts).
- Masquage : les secrets sont remplacés avant génération (donc même lorsqu'ils sont échappés dans la sortie) puis une seconde fois après le rendu.
- GraphQL : Apollo Client, urql et Python gql détectent le body JSON POST (ou query/variables/operationName d'une URL GET). Hors requête GraphQL, ils se replient sur fetch/httpx. Apollo et urql n'émettent pas `operationName` ; gql le transmet.
- Limites des extraits : contentType des parties texte ignoré par Ruby, Dart et Kotlin ; RestSharp mappe les méthodes usuelles (une méthode inconnue devient POST) ; `fetch` garde le body fichier en `Deno.readFile` (lot 1) ; certains extraits supposent les paquets/features documentés (reqwest `multipart`, OkHttp, HttpClient, etc.).
- Tests : `codegen_snapshots.rs` (insta, 25 instantanés sur 5 cas : GET, JSON piégé, multipart indenté 4, fichier, GraphQL ; option indent vérifiée) ; `codegen_exec.rs` (25 tests conditionnels, journal comparé) ; `request/codegen.test.tsx` (liste issue du registre et options transmises) ; test cœur `codegen_unrendered_keeps_variable_markers`.
- Tests d'exécution ignorés faute de runtime ou de bibliothèque sur le poste : wget, HTTPie, axios, Apollo Client, urql, Go, PHP Guzzle et cURL, Ruby, Swift, Kotlin OkHttp, Dart, C libcurl. La CI (plan 69) doit les couvrir. RestSharp ajoute « charset=utf-8 » au Content-Type : le test compare le type média.
