# 17 : Visualiseur de réponse

> Afficher toute réponse, y compris de plusieurs centaines de Mo, sans geler l'interface : vues Pretty, Raw, Preview, Hex, timings, filtres JSONPath et vue tableau.

**Phase :** P1 · **Dépend de :** [02](02-spikes-techniques.md) (spike gros bodies, IPC), [13](13-editeur-requete-http.md)

## 1. Vues
| Vue | Détail |
|---|---|
| Pretty | Formatée et colorée (JSON, XML, HTML, JS), repli de blocs |
| Raw | Octets tels que reçus, avec la callback de debug libcurl (requête et réponse brutes) |
| Preview | HTML rendu dans une iframe `sandbox` sans scripts par défaut (option par onglet), origine opaque, sans accès à l'IPC ; images ; PDF |
| Hex | Vue hexadécimale virtualisée |
| Headers, cookies reçus, statut | Taille (headers et body, compressé et décompressé), durée |
| **Timings** | Cascade DNS, TCP, TLS, TTFB, téléchargement |

- Décompression gzip, deflate, brotli.
- **Enregistrer la réponse** dans un fichier, ou comme **exemple** de la requête (`*.examples/`, [03](03-format-fichiers.md#4-schémas-de-base-exemples)).

## 2. Gros bodies
- Body sur disque au-delà de 1 Mo, lu par mmap.
- Le cœur calcule l'**index des lignes** et, pour JSON, une version reformatée en flux (sans arbre complet en mémoire).
- Jusqu'à 5 Mo (paramètre) : CodeMirror classique. Au-delà : **visualiseur virtuel maison** ; seules les lignes visibles sont demandées au cœur (`uf://`, lecture par plages) et colorées côté UI.
- Recherche, **JSONPath et jq** s'exécutent dans le cœur, en flux, et renvoient des positions.
- **Vue tableau** automatique pour les tableaux d'objets, paginée côté cœur.
- Onglets inactifs : la réponse est déchargée au-delà de N onglets et relue depuis l'historique au besoin.

## Backend de test
`/gzip`, `/deflate`, `/brotli`, `/html`, `/xml`, `/image/png`, `/pdf`, `/json/large` ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Réponse JSON de 500 Mo : défilement à 60 fps, RAM de l'UI < +100 Mo (banc).
- [ ] Un filtre JSONPath sur 500 Mo renvoie ses premiers résultats sans geler l'UI.
- [ ] La Preview HTML n'exécute aucun script par défaut et n'accède pas à l'IPC (test de sécurité).
