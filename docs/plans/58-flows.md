# 58 : Flows (éditeur visuel des automatisations)

**Phase** P4 · **Statut** à faire · **Dépend de** 31, 32, 33

## But
Le même `.auto.yaml` vu comme un graphe, avec branches conditionnelles et étapes parallèles ; toujours textuel, diffable, exécutable par `ufetch run`.

## À construire

### Format (extensions de `uf-model/src/automation.rs`)
```yaml
  - id: choix
    branch:
      - when: "{{ steps.login.status == 200 }}"
        steps: [ … ]
      - else: true
        steps: [ … ]
  - id: enParallele
    parallel:
      - steps: [ … ]        # branche A
      - steps: [ … ]        # branche B
    join: all               # all | any
  - id: parCategorie
    loop: { forEach: "{{…}}", as: c, concurrency: 4 }
    group: { steps: [ … ] }
```
Aucune coordonnée de nœud dans le fichier : la disposition est calculée.

### Moteur (`uf-runner`)
- `branch` : première condition vraie, sinon `else`.
- `parallel` : branches lancées simultanément (tâches tokio), contextes `steps` isolés puis fusionnés à la jonction (conflit de noms d'étapes interdit à la validation) ; `join: all | any`.
- `concurrency` sur les boucles : sémaphore plafonnant les itérations simultanées ; ordre de `collected` = ordre des éléments source.
- Délais (`delayMs`) appliqués par branche.

### UI
- Graphe : nœuds = étapes, groupes, boucles, branches, parallèles ; arêtes = ordre et passage des sorties. Disposition automatique (dagre/ELK en JS, chargé à la demande).
- Bascule liste ↔ graphe sans perte (les deux éditent le même modèle).
- Exécution en direct : état de chaque nœud.

## Tests
- Édition en graphe puis en liste : même fichier (octet pour octet après émission canonique).
- Parallèle : horodatages du backend qui se recouvrent (`/delay/500` dans chaque branche).
- `concurrency: 4` : jamais plus de 4 requêtes simultanées (compteur de requêtes en cours côté backend : `GET /__admin/inflight-max`, à ajouter).

## Critères d'acceptation
- [ ] Une automatisation éditée en graphe puis en liste produit le même fichier.
- [ ] Deux branches parallèles s'exécutent réellement en parallèle (horodatages du backend).
- [ ] `concurrency: 4` ne dépasse jamais 4 requêtes simultanées.
