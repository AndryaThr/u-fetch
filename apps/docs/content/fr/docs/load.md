---
summary: Envoyez vos requêtes avec de nombreux utilisateurs virtuels et lisez débit, échecs et latences. Ne testez que des serveurs qui vous appartiennent.
badge: desktop
next: cli/load.md, automations.md
---

# Tests de charge

Un test de charge envoie vos requêtes avec plusieurs utilisateurs virtuels et mesure ce que le serveur supporte : débit, part d’échecs et latences.

Testez seulement un serveur dont vous avez la charge. Un test peut le ralentir ou l’arrêter.

## Lancer un test

1. Ouvrez une collection, puis l’outil **Test de charge**.
2. Dans **À envoyer**, choisissez une requête, un dossier, une automatisation ou toute la collection.
3. Choisissez le rythme :
   - **Utilisateurs virtuels en boucle** : chacun rejoue le scénario et attend ses réponses. Convient pour savoir combien de personnes le serveur accepte en même temps.
   - **Débit fixe** : les requêtes partent au rythme demandé, même si le serveur ralentit. Convient pour vérifier un objectif de requêtes par seconde.
4. Choisissez une durée, un nombre de passages ou des paliers, puis **Démarrer**.

Les courbes avancent pendant le test. Un test en cours ne modifie ni l’historique ni les variables de la collection.

## Ce qui est envoyé

Les requêtes partent comme depuis leur onglet : environnement actif, authentification, scripts et tests compris. Chaque utilisateur virtuel garde ses propres variables et ses propres connexions.

Une requête sans script ni valeur générée est préparée une seule fois par seconde. Les scripts rendent chaque envoi plus lourd : pour mesurer le débit maximal d’un serveur, préférez une requête sans script.

Avec une requête WebSocket, chaque utilisateur virtuel ouvre une connexion, envoie un message et mesure le délai jusqu’à son accusé. Avec une requête SSE, il ouvre la connexion et compte les messages reçus.

## Lire le résultat

- **p50**, **p90**, **p99** : la moitié, 90 % et 99 % des réponses sont arrivées dans ce délai.
- **Part d’échecs** : réponses dont un test a échoué, ou de statut 400 et plus s’il n’y a pas de test, et requêtes sans réponse.
- **Départs abandonnés** : avec un débit fixe, tous les utilisateurs virtuels étaient pris. Augmentez leur nombre.

Les limites transforment ces mesures en réussite ou en échec. Sans limite, le moindre échec fait échouer le test.

## Comparer deux versions

Écrivez le nom de la version dans **Version mesurée** avant chaque test. Ouvrez ensuite le rapport récent et choisissez l’ancien dans **Comparer à**. Un écart de plus de 10 % dans le mauvais sens est signalé comme une régression.

Comparez des tests faits sur la même machine, avec les mêmes réglages.

## Partager et automatiser

**Enregistrer le test** écrit un fichier dans le dossier `loads` de la collection, à partager avec elle :

```yaml
format: 1
id: PEAK
name: Heure de pointe
scenario: collection/users
vus: 1
stages:
  - durationSecs: 30
    target: 50
  - durationSecs: 60
    target: 50
thresholds:
  maxErrorRate: 0.01
  maxP99Ms: 300
```

Lancez ce fichier dans un job CI avec [`ufetch load`](cli/load.md). Un rapport s’exporte en HTML ou en JSON, et un test de requêtes HTTP en script k6.
