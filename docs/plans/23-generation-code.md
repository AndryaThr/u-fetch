# 23 : Génération de code

**Phase** P1 (lot 1) + lot P2 · **Statut** à faire · **Dépend de** 13, 14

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
- [ ] Le code curl généré, exécuté contre le backend de test, produit la même requête que u-fetch (journal comparé).

### Lot 2 (P2)
- [ ] Lot 2 : test d'exécution pour chaque langage installé sur le poste (les autres sont ignorés avec un avertissement, puis couverts par la CI, plan 69).

### Tous lots
- [ ] Aucun secret en clair dans le code généré.
