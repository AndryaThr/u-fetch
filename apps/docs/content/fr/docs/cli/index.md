# Ligne de commande

`ufetch` fonctionne sans l’application, par exemple dans une tâche de CI. Il lit les mêmes collections et donne les mêmes résultats.

```bash
ufetch run ./shop -e staging
```

## Profils

Un profil contient les options d’une commande, en YAML ou en JSON. Ses clés sont les noms longs des options.

```yaml
# ci.profile.yaml
$schema: ./profile.schema.json
command: run
target: ./shop
environment: staging
iterations: 3
delay-request: 500
reporters: [cli, junit]
reporter-junit-export: out/junit.xml
bail: true
```

```bash
ufetch run -p ci.profile.yaml
ufetch -p ci.profile.yaml                     # le profil donne la commande
ufetch run -p ci.profile.yaml --iterations 1  # la ligne de commande l’emporte
```

Une option répétable prend une liste. Une option comme `--env-var` prend un objet. Les chemins partent du dossier du profil.

La valeur la plus forte l’emporte, dans cet ordre : la ligne de commande, une variable comme `UFETCH_ITERATIONS`, les profils `-p` du dernier au premier, votre profil par défaut, puis les paramètres de l’application.

Un profil ne contient jamais de secret. Donnez plutôt le nom d’une variable du système : `env-var-from-env: { apiKey: API_KEY }`.

## Codes de sortie

- `0` : succès.
- `1` : une requête, un test ou la commande a échoué.
- `2` : une option ou un profil n’est pas valide. Rien n’a été envoyé.
- `130` : arrêt avec Ctrl+C.

## Merge git

L’application peut déclarer `ufetch` comme driver de merge d’un dépôt (outil Git, « Installer le driver de merge »). `git merge` fusionne alors les fichiers de la collection champ par champ : seul un champ modifié des deux côtés est un conflit.

Le fichier `.gitattributes` est commité avec la collection, mais git ne partage jamais la commande elle-même. Déclarez-la une fois dans chaque clone, par exemple dans une tâche de CI :

```bash
git config merge.ufetch.driver "ufetch merge-driver %O %A %B %P"
git merge feature
```

## Options communes

<!-- options -->

- `-p`, `--profile <profile>` : Lit des options dans un profil : un fichier, ou le nom d’un de vos profils. Répétable, le dernier l’emporte.
- `--lang <en|fr|es>` : Langue des messages.
- `--output-format <human|json|jsonl>` : Format du résultat : texte, un document JSON, ou un objet JSON par ligne. [human]
- `--no-color` : Affiche sans couleurs.
- `-q`, `--quiet` : Affiche seulement le résultat et les échecs.
- `-v`, `--verbose` : Affiche plus de détails.
- `-h`, `--help` : Affiche cette aide.
- `-V`, `--version` : Affiche la version.

<!-- /options -->
