# 13 : Éditeur et envoi de requêtes HTTP

> Le cœur du produit : éditer une requête HTTP complète et l'envoyer par libcurl, avec un surcoût inférieur à 1 ms par rapport à `curl`.

**Phase :** P1 · **Dépend de :** [02](02-spikes-techniques.md) (libcurl, IPC), [03](03-format-fichiers.md), [09](09-parametres.md) (requêtes par défaut)

## 1. Éditeur
| Partie | Détail |
|---|---|
| Méthodes | GET, POST, PUT, PATCH, DELETE, HEAD, OPTIONS, TRACE, CONNECT et **méthodes personnalisées** (PURGE, PROPFIND…) |
| URL | Paramètres de requête synchronisés avec l'URL dans les deux sens ; paramètres de chemin `:id` ; encodage automatique désactivable |
| Headers | Tableau clé/valeur/description activables un à un ; édition en masse (texte) ; autocomplétion des noms et valeurs courantes ; affichage des headers implicites (User-Agent, Content-Length…) |
| Body | none, form-data (texte et fichiers, content-type par champ), x-www-form-urlencoded, raw (JSON, XML, texte, HTML, JS), binary. Éditeurs CodeMirror 6 |
| Réglages par requête | Timeout ; redirections (suivre, max, conserver la méthode, Authorization sur redirection) ; vérification TLS ; version HTTP forcée ; protocoles et chiffrements TLS ; désactiver le cookie jar ; supprimer le Referer |
| Docs | Champ `docs` Markdown par requête, dossier et collection |

Les valeurs non précisées viennent des **requêtes par défaut** (plan 09) puis de `_folder.yaml`.

### SOAP brut
Une requête `.soap.yaml` minimale : POST XML + `SOAPAction` (SOAP 1.1) ou `action` dans le Content-Type (1.2), éditeur XML. Suffit pour exécuter les requêtes SOAP importées de Postman. Le SOAP complet (WSDL, XSD) est le plan [46](46-soap-complet.md).

## 2. Cycle d'un envoi
1. L'UI appelle `send(request_id, overrides)` et reçoit un `exec_id` immédiatement.
2. Le cœur fusionne collection → dossier → requête (auth, headers, variables).
3. (Scripts pre-request : plan 26.)
4. Templates résolus (plan 14), puis auth appliquée (plan 16).
5. Transfert libcurl (boucle `curl::multi` sur un thread dédié). Événements `dns`, `connected`, `tls`, `headers`, `progress`, `done` poussés sur un **Channel**.
6. Body en mémoire s'il fait moins de 1 Mo, sinon dans un fichier temporaire.
7. (Scripts post-response et tests : plans 26 et 27.)
8. Écriture asynchrone dans l'historique (plan 18).
9. L'UI reçoit `done` et lit le body via `uf://body/{exec_id}?offset=&len=`.

Annulation : `cancel(exec_id)` retire le handle du multi, sans attendre le timeout.

### Performance
- Handles curl réutilisés (keep-alive, session TLS, cache DNS).
- Pas de JSON intermédiaire entre la résolution et curl ; requête sans script = aucun passage par QuickJS.
- HTTP/1.1 et HTTP/2 (nghttp2) dès P1.

## Backend de test
Echo enrichi (JSON, urlencoded, multipart résumé par taille + SHA-256, binaire), `/get`, `/post`…, `/headers`, `/redirect/:n`, `/redirect-to`, `/drip`, `POST /soap/raw` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Chaque type de body arrive intact au backend de test (vérifié par l'echo).
- [ ] Surcoût d'envoi < 1 ms au p50 par rapport à `curl` (banc).
- [ ] L'annulation interrompt un `/drip` immédiatement.
- [ ] Une requête SOAP brute importée de Postman s'exécute.
