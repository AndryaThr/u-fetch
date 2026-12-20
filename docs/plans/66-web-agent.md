# 66 : Version web : agent local et relais d'équipe

> `ufetch serve` donne à la version web la **parité complète** avec le desktop : les requêtes, git SSH, gRPC, MQTT, mTLS, proxy et MCP passent par le moteur natif.

**Phase :** P7 · **Dépend de :** [33](33-cli-profils.md), [65](65-web-socle.md)

## Trois modes d'exécution
| Mode | Fonctionnement | Couverture |
|---|---|---|
| **Direct** | `fetch`, WebSocket, EventSource du navigateur | API avec CORS ; fonctions limitées |
| **Agent local** (recommandé) | `ufetch serve` écoute sur `127.0.0.1` ; la page s'y **appaire** par un jeton unique affiché dans le terminal, ou un lien `ufetch://pair` | **Parité complète**, hors ligne |
| **Relais d'équipe** (auto-hébergé, facultatif) | `ufetch serve --relay` sur un serveur de l'équipe, avec authentification et **liste d'hôtes autorisés** (protection SSRF) | Équipes qui n'installent pas l'agent sur chaque poste |

Le projet ne fournit **aucun relais public** : ce serait un service cloud et un intermédiaire sur le trafic des utilisateurs, contraire aux principes.

`ufetch serve` **sert aussi l'interface web elle-même** : version web entièrement hors ligne, sans le VPS.

## Parité des fonctions
| Fonction | Desktop | Web direct | Web + agent |
|---|:-:|:-:|:-:|
| Collections, variables, scripts, tests, automatisations, runner, import/export, codegen, diff | ✅ | ✅ | ✅ |
| API sans CORS ; en-têtes interdits, mTLS, proxy, NTLM/Kerberos, version HTTP | ✅ | ❌ | ✅ |
| Timings détaillés | ✅ | partiel | ✅ |
| GraphQL, SOAP | ✅ | si CORS | ✅ |
| WebSocket (headers de handshake), SSE, Socket.IO | ✅ | partiel | ✅ |
| gRPC natif, MQTT sur TCP | ✅ | gRPC-Web, MQTT sur WS | ✅ |
| Git HTTPS / SSH | ✅ | si CORS / ❌ | ✅ |
| Serveur MCP, mock, proxy de capture, moteur de charge | ✅ | ❌ | ✅ (exécutés par l'agent) |
| Trousseau de l'OS | ✅ | coffre chiffré | ✅ |

## Sécurité de l'agent
- Écoute sur `127.0.0.1` uniquement ; jeton d'appairage ; vérification de l'`Origin` (DNS rebinding).
- L'agent peut fournir le **trousseau de l'OS** à la place du coffre du navigateur.
- Relais : authentification obligatoire, liste d'hôtes autorisés, journal des requêtes relayées.

## Critères d'acceptation
- [ ] Le mode direct signale les limitations et propose l'appairage dès qu'une requête échoue pour CORS.
- [ ] Avec l'agent, les tests d'intégration du desktop passent depuis la version web.
- [ ] Une page d'une autre origine ne peut pas utiliser l'agent (test).
