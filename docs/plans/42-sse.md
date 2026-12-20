# 42 : SSE (Server-Sent Events)

> Flux SSE en GET ou POST avec body, reprise par `Last-Event-ID`, détection automatique sur une requête HTTP, assemblage des fragments (streaming LLM).

**Phase :** P3 · **Dépend de :** [40](40-moteur-temps-reel.md)

## Format
```yaml
# collection/temps-reel/notifications.sse.yaml
format: 1
id: 01JFT0SSE0000000000000000A
name: Notifications
method: GET                            # POST accepté (API LLM en streaming, etc.)
url: "{{baseUrl}}/events"
headers:
  - { name: Authorization, value: "Bearer {{authToken}}" }
body: { type: none }
sse:
  events: [order.created, order.paid]  # filtre facultatif sur le champ event
  lastEventId: ""
  reconnect: true                      # respecte le champ retry du serveur
  showComments: false                  # lignes « : heartbeat »
```

## Fonctions
| Fonction | Détail |
|---|---|
| Flux | Parsing conforme (`event`, `data` multiligne, `id`, `retry`, commentaires) ; JSON de `data` formaté |
| Méthodes et body | GET et **POST avec body** ; tous les réglages HTTP, car le flux passe par le **pipeline libcurl en streaming** (parser maison au-dessus) |
| Reprise | Reconnexion avec `Last-Event-ID`, respect du `retry`, séparateur dans le journal |
| Filtrage | Par type d'événement et filtres du journal |
| **Détection automatique** | Une requête HTTP qui reçoit `text/event-stream` passe en vue flux, dans la même réponse |
| **Assemblage** | Concatène un champ des événements (ex. `$.choices[0].delta.content`) pour afficher le texte final d'une réponse LLM |

## Backend de test
`/sse` (`Last-Event-ID`, `retry`), `/sse/post`, `/sse/typed`, `/sse/llm`, coupures simulées ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Une reprise après coupure utilise `Last-Event-ID` et ne perd aucun événement.
- [ ] Une requête HTTP ordinaire vers `/sse` bascule automatiquement en vue flux.
- [ ] L'assemblage de `/sse/llm` reconstitue le texte complet.
