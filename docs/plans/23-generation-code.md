# 23 : Génération de code

> « Copier comme… » : transformer une requête en code dans le langage de son choix. Trois langages en P1, tous les autres en P2.

**Phase :** P1 (lot 1) + lot P2 · **Dépend de :** [13](13-editeur-requete-http.md), [14](14-variables-environnements.md)

## Périmètre
- Trait interne `CodeGen`, un module par langage/bibliothèque, réutilisé plus tard par les plugins WASM (plan 64).
- Variables : résolues avec l'environnement actif, ou laissées en `{{var}}` (option). Secrets remplacés par un marqueur, jamais copiés en clair.
- Menu contextuel « Copier comme… » et panneau d'aperçu avec coloration.
- Requêtes GraphQL et SOAP : génération adaptée (body JSON GraphQL, enveloppe XML).

### Lot 1 (P1)
curl, fetch (JavaScript), Python requests.

### Lot 2 (P2)
wget, HTTPie, PowerShell, axios, Node http, Python httpx, Go, Java (OkHttp, HttpClient), C# (HttpClient, RestSharp), PHP (Guzzle, cURL), Ruby, Rust (reqwest), Swift, Kotlin, Dart, C (libcurl) ; GraphQL : Apollo Client, urql, Python gql.

Les générateurs propres à SOAP (zeep, JAX-WS, WCF, SoapClient) arrivent avec le plan [46](46-soap-complet.md).

## Critères d'acceptation
- [ ] Le code curl généré, exécuté contre le backend de test, produit la même requête que u-fetch (journal comparé).
- [ ] Lot 2 : test d'exécution pour chaque langage installé sur le poste (les autres sont ignorés avec un avertissement, puis couverts par la CI, plan 69).
- [ ] Aucun secret en clair dans le code généré.
