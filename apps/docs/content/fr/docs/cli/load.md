# `ufetch load`

Envoie la même requête, ou tout un scénario, avec plusieurs utilisateurs virtuels, puis donne le débit, la part d’échecs et les latences.

```bash
ufetch load collection/users/list.req.yaml --vus 50 --duration 30s
ufetch load https://api.example.com/health --rate 200 --duration 1m
ufetch load loads/peak.load.yaml --reporter-html-export out/peak.html
```

La cible est une requête, un dossier (ses requêtes HTTP dans l’ordre), une automatisation, une requête WebSocket ou SSE, un fichier `*.load.yaml` ou une URL.

## Rythme

- `--vus` : chaque utilisateur virtuel rejoue le scénario en boucle, et attend sa réponse avant de continuer.
- `--rate` : les requêtes partent à ce rythme, même si les réponses tardent. `--vus` est alors le nombre maximal de scénarios en cours ; un départ sans utilisateur libre est abandonné et compté.
- `--stage` : la cible change régulièrement pendant la durée du palier. `--stage 30s:50 --stage 1m:50 --stage 10s:0` monte à 50, tient une minute, puis redescend.

Sans `--duration`, `--iterations` ni `--stage`, le test dure 10 secondes.

## Réussite et échec

Une réponse est un échec si l’un de ses tests échoue. Sans test, un statut 400 ou plus est un échec. La commande sort avec le code 1 si une limite est franchie ; sans `--max-error-rate`, aucun échec n’est toléré.

## Comparer deux versions

```bash
ufetch load loads/peak.load.yaml --label main --reporter-json-export main.json
ufetch load loads/peak.load.yaml --label feature --compare main.json --tolerance 15
```

Une latence en hausse ou un débit en baisse au-delà de la tolérance fait échouer la commande. Pour comparer deux rapports déjà écrits sans rien envoyer : `ufetch load feature.json --compare main.json`.

## Export k6

`--export-k6 script.js` écrit un script [k6](https://k6.io) qui envoie les mêmes requêtes au même rythme. Les secrets n’y sont pas : le script les lit dans des variables indiquées en tête. Les scripts, les tests et les valeurs générées ne sont pas repris.

## Options

<!-- options -->

Lance un test de charge sur une requête, un dossier, une automatisation ou une URL.

**Arguments**

- `target` : Requête, dossier, automatisation, fichier *.load.yaml ou URL. Un rapport JSON est relu sans rien envoyer.

**Options**

- `-e`, `--environment <environment>` : Environnement à utiliser : un nom, un identifiant ou un fichier.
- `-g`, `--globals <globals>` : Fichier de variables globales.
- `--env-var <env-var>` : Donne une variable d’environnement de la requête : nom=valeur. Répétable.
- `--env-var-from-env <env-var-from-env>` : Donne une variable secrète depuis une variable du système : nom=VARIABLE. Répétable.
- `--global-var <global-var>` : Donne une variable globale : nom=valeur. Répétable.
- `--timeout-request <timeout-request>` : Durée maximale d’une requête, en millisecondes.
- `-k`, `--insecure` : Ne vérifie pas les certificats TLS.
- `--trust` : Autorise les scripts pour cette exécution seulement.
- `--persist-variables` : Enregistre les variables modifiées par les scripts.
- `--update-snapshots` : Remplace les snapshots au lieu de les comparer.
- `-u`, `--vus <vus>` : Utilisateurs virtuels qui travaillent en même temps.
- `-d`, `--duration <duration>` : Durée du test : 30s, 5m, 1h.
- `-n`, `--iterations <iterations>` : Nombre de passages complets du scénario, partagés entre les utilisateurs virtuels.
- `-r`, `--rate <rate>` : Requêtes à lancer par seconde, quels que soient les temps de réponse.
- `-s`, `--stage <stage>` : Palier de montée en charge, sous la forme durée:cible (30s:50). À répéter pour enchaîner les paliers. La cible est un nombre d’utilisateurs virtuels, ou un débit avec --rate.
- `--threads <threads>` : Threads d’envoi. Par défaut, un par cœur.
- `--max-error-rate <max-error-rate>` : Part d’échecs acceptée, en pourcentage. 0 par défaut.
- `--max-p50 <max-p50>` : Latence p50 acceptée, en millisecondes.
- `--max-p90 <max-p90>` : Latence p90 acceptée, en millisecondes.
- `--max-p99 <max-p99>` : Latence p99 acceptée, en millisecondes.
- `--min-rps <min-rps>` : Débit minimal accepté, en requêtes par seconde.
- `--label <label>` : Nom de la version mesurée (branche, étiquette…), gardé dans le rapport.
- `--reporter-json-export <reporter-json-export>` : Fichier où écrire le rapport JSON.
- `--reporter-html-export <reporter-html-export>` : Fichier où écrire le rapport HTML.
- `--compare <compare>` : Rapport JSON auquel comparer le résultat. Une régression fait échouer la commande.
- `--tolerance <tolerance>` : Écart accepté lors d’une comparaison, en pourcentage. [10]
- `--export-k6 <export-k6>` : Écrit le test sous forme de script k6 dans ce fichier, sans rien envoyer.

<!-- /options -->
