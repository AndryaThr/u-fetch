# Questions et réponses

## Faut-il un compte ?

Non. Il n’y a ni compte ni télémétrie, et vos collections et vos requêtes ne passent jamais par un serveur à nous. Nous recevons seulement le feedback que vous choisissez d’envoyer.

## Où sont mes données ?

Dans le dossier de chaque collection, en fichiers texte. L’historique, les cookies et les valeurs courantes restent dans son dossier `.ufetch/`, sur cet ordinateur. Les secrets sont dans le trousseau de votre système.

## Comment partager une collection ?

Avec Git : poussez le dossier vers un dépôt que votre équipe peut lire. Voir [Git](git.md).

## Pourquoi les scripts ne s’exécutent-ils pas ?

La collection n’est pas encore approuvée. Lisez ses scripts, puis choisissez **Approuver les scripts**. Dans un terminal : [`ufetch collections trust`](cli/collections.md).

## Un certificat est refusé

Le serveur utilise une autorité que votre système ne connaît pas. Ajoutez-la dans les paramètres, avec les certificats. Désactiver le contrôle vous cache aussi le problème : évitez-le ailleurs que sur un serveur de test.

## Les requêtes échouent derrière un proxy

u-fetch suit le proxy du système. Choisissez-en un autre dans **Paramètres > Réseau et TLS**, avec ses exclusions.

## Il manque un secret

La valeur n’est pas dans le trousseau de cet ordinateur. Saisissez-la quand u-fetch la demande, ou passez `UFETCH_VAR_<nom>` dans un terminal. Sur un Linux sans trousseau, seule la seconde solution est possible.

## Puis-je modifier les fichiers à la main ?

Oui. L’application montre aussitôt le changement. Un [JSON Schema](format-reference.md) donne la complétion dans votre éditeur, et [`ufetch fmt`](cli/fmt.md) remet un fichier en ordre.

## Mes fichiers s’ouvriront-ils dans les prochaines versions ?

Oui : voir l’engagement dans [Format de fichiers](format.md#compatibilité).

## Pourquoi la version web refuse-t-elle ma requête ?

Un navigateur ne laisse une page appeler que les serveurs qui l’acceptent. Cette règle, nommée CORS, protège vos visites ; la version web ne peut pas la couper. [Limites du navigateur](browser-limits.md) montre comment l’autoriser dans votre propre API, et trois façons de s’en passer.

## Quelle version choisir ?

La version web pour découvrir u-fetch ou appeler une API qui accepte les navigateurs. L’[application de bureau](../downloads.md) pour tout le reste : elle appelle n’importe quel serveur et contient toutes les fonctions.

## Quels systèmes sont pris en charge ?

Windows et Linux, et une [version web](web.md).
