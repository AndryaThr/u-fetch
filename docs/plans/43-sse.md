# 43 : SSE (Server-Sent Events)

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 41

## But
Flux SSE en GET ou POST avec body, reprise par `Last-Event-ID`, bascule automatique d'une requête HTTP qui reçoit `text/event-stream`, assemblage des fragments (streaming LLM).

## Format `*.sse.yaml`
```yaml
format: 1
id: 01JFT0SSE0000000000000000A
name: Notifications
method: GET                            # POST accepté
url: "{{baseUrl}}/events"
headers:
  - { name: Authorization, value: "Bearer {{authToken}}" }
body: { type: none }
sse:
  events: [order.created, order.paid]  # filtre facultatif sur `event`
  lastEventId: ""
  reconnect: true                      # respecte `retry`
  showComments: false                  # lignes « : heartbeat »
  assemble: $.choices[0].delta.content # facultatif : concatène ce champ
```
`record!` `SseRequest` (champs HTTP de `.req.yaml` + `sse`), `Kind::Sse`, corpus, schéma.

## À construire
- `crates/uf-exec/src/realtime/sse.rs` : parser SSE conforme (WHATWG : `event`, `data` multiligne, `id`, `retry`, commentaires, BOM, CR/LF/CRLF) **au-dessus du pipeline libcurl en streaming** (callback d'écriture du moteur du plan 13), donc tous les réglages HTTP s'appliquent (auth, proxy, TLS, cookies).
- `Adapter` du plan 41 : chaque événement = `Event { kind: event:<nom>, payload: data }` ; JSON de `data` formaté dans le détail.
- Reprise : reconnexion avec `Last-Event-ID`, délai `retry`, séparateur dans le journal.
- Bascule : le moteur HTTP signale `Content-Type: text/event-stream` dans `ExecEvent::Headers` ; l'UI passe la réponse en vue flux, le body est consommé par le parser au lieu du `BodyStore`.
- Assemblage : concaténation du JSONPath `assemble` sur les événements, texte final affiché à part.

## Backend de test (`tests/server/src/routes/sse.js`)
`/sse` (honore `Last-Event-ID`, envoie `retry`), `/sse/post` (POST avec body), `/sse/typed` (plusieurs `event`), `/sse/llm` (fragments façon OpenAI `choices[0].delta.content` puis `[DONE]`), coupure simulée après N événements (`?dropAfter=`). Tests `node:test`.

## Critères d'acceptation
- [x] Une reprise après coupure utilise `Last-Event-ID` et ne perd aucun événement.
- [x] Une requête HTTP ordinaire vers `/sse` bascule automatiquement en vue flux.
- [x] L'assemblage de `/sse/llm` reconstitue le texte complet.

## Décisions et écarts
- Bascule : le moteur émet `ExecEvent::Stream { events }` ; la réponse passe en vue « Événements » dès le premier. Le body est aussi gardé, pour que scripts, tests, exemples et historique marchent comme pour toute réponse. Le timeout de la requête s'applique ; un `.sse.yaml` n'en a pas.
- Une réponse compressée n'est pas lue au fil de l'eau : elle s'affiche une fois finie.
- L'assemblage est fait par l'interface, sur les événements affichés.
