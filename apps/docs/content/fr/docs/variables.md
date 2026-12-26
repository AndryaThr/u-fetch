---
summary: Écrivez une valeur une fois et réutilisez-la partout. Un environnement change les valeurs selon le serveur, et un secret reste dans le trousseau, hors des fichiers.
next: authentication.md, scripts.md, git.md
---

# Variables et secrets

Écrivez `{{nom}}` n’importe où dans une requête : adresse, paramètres, en-têtes, corps, authentification. Survolez-le pour voir sa valeur et sa provenance.

## Ordre

Quand un nom existe à plusieurs endroits, le dernier de cette liste gagne, comme dans Postman :

1. **Variables globales** : communes à toutes vos collections, sur cet ordinateur.
2. **Collection**, puis ses dossiers : le dossier le plus proche gagne.
3. **Environnement** : celui choisi dans la fenêtre.
4. **Données** : la ligne en cours du fichier donné à une exécution.
5. **Locale** : posée par un script pour cette requête seulement.

En ligne de commande, `--env-var nom=valeur` et `UFETCH_VAR_nom` l’emportent sur tout.

## Valeur initiale et valeur courante

La **valeur initiale** est écrite dans la collection et partagée avec Git. La **valeur courante** reste dans `.ufetch/`, que Git ignore : changez-la librement, personne d’autre ne la voit.

## Secrets

Marquez une variable comme **secrète** et sa valeur quitte le fichier : elle va au trousseau de votre système (Gestionnaire d’identification de Windows, ou Secret Service sous Linux). Un collègue qui ouvre la collection est invité à saisir la sienne.

Pour partager un secret dans une équipe, ajoutez la clé publique de chaque personne dans **Secrets d’équipe**. La valeur est alors chiffrée avec `age` dans `environments/<nom>.secrets.age`, un fichier qui peut être committé.

Dans une tâche de CI, passez la valeur dans une variable : `UFETCH_VAR_apiKey`. Voir [`ufetch secrets`](cli/secrets.md) et [`ufetch scan`](cli/scan.md), qui trouve les secrets avant qu’ils n’arrivent dans Git.

## Environnement protégé

Un environnement protégé, comme la production, demande une confirmation avant chaque envoi. Les agents reliés au [serveur MCP](cli/mcp.md) ne peuvent pas s’en servir, sauf si vous l’autorisez.

## Valeurs générées

Les noms qui commencent par `$` donnent une nouvelle valeur à chaque fois : `{{$guid}}`, `{{$timestamp}}`, `{{$isoTimestamp}}`, `{{$randomInt}}`, `{{$randomEmail}}`, `{{$randomFullName}}`… Toutes les variables dynamiques de Postman sont prises en charge, sans accès au réseau.
