# Requêtes et réponses

## Écrire une requête

Une requête a une méthode, une adresse et des onglets pour ses paramètres, en-têtes, corps, authentification, scripts, tests et réglages.

- **Paramètres de chemin** : écrivez `/users/:id`, puis remplissez `id` dans les paramètres.
- **Lignes désactivées** : décochez la case devant une ligne pour la garder dans le fichier sans l’envoyer.
- **Corps** : JSON, XML, texte, HTML, JavaScript, formulaire, URL-encoded ou un fichier. Un corps texte de plus de 64 Ko est rangé dans son propre fichier, à côté de la requête.
- **Réglages** : délai maximal, redirections, version HTTP, proxy ou TLS pour cette requête seulement.

Ce qu’une requête ne dit pas vient de son dossier, puis de la collection, puis de vos paramètres. L’onglet d’authentification montre d’où vient la valeur utilisée.

## L’envoyer

`Ctrl+Entrée` envoie la requête. **Annuler** l’arrête et ferme aussitôt la connexion.

**Copier comme…** donne la même requête pour cURL et pour les langages et bibliothèques courants.

## Lire la réponse

- **Corps** : texte mis en forme, arbre, tableau, aperçu, hexadécimal. Un corps de plusieurs centaines de mégaoctets s’ouvre sans remplir la mémoire.
- **Filtre** : une expression JSONPath comme `$.items[*].name`, ou une expression XPath pour du XML.
- **Temps** : résolution du nom, connexion, TLS, attente et téléchargement.
- **Tests** : le résultat de vos assertions et de vos scripts.

L’aperçu HTML n’exécute jamais les scripts de la page, sauf si vous l’autorisez dans les paramètres. Une page construite par ses scripts peut donc y rester incomplète : **Ouvrir dans le navigateur** la montre en entier.

Les images, les styles et les polices de la page ne se chargent que si vous le demandez, avec **Charger** ou, pour un site choisi, **Toujours**. u-fetch les demande avec le proxy et les certificats de la requête, sans cookies ni authentification. Une page publique ne peut pas faire joindre une adresse de votre ordinateur ou de votre réseau. L’onglet **Inspection** liste ces demandes, échecs compris.

## Garder et comparer

- Les **exemples** sont des réponses enregistrées. Ils documentent la requête et alimentent le [serveur de mock](mock.md).
- Les **snapshots** figent une réponse de référence ; les réponses suivantes lui sont comparées, avec des champs ignorés et des tolérances.
- L’**historique** garde ce que vous avez envoyé, sur cet ordinateur seulement. Les valeurs secrètes y sont masquées, sauf demande contraire.

## Vérifier sans script

L’onglet des tests contrôle le statut, les en-têtes, la durée et le JSON Schema de la réponse :

```yaml
expect:
  status: [200, 201]
  headers: { Content-Type: application/json }
  maxTimeMs: 500
```

Le menu d’une valeur de la réponse la transforme en assertion.
