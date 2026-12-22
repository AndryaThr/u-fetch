# `ufetch secrets`

Une valeur n’est jamais affichée ni donnée en argument, où d’autres programmes pourraient la lire. Sans `--from-env`, elle est lue sur l’entrée standard.

```bash
ufetch secrets list -c ./shop
ufetch secrets set apiKey -c ./shop -e staging --from-env API_KEY
```

## Options

<!-- options -->

### `ufetch secrets list`

Liste les variables secrètes et indique si elles ont une valeur.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]
- `-e`, `--environment <environment>` : Nom ou identifiant de l’environnement. Par défaut, tous.

### `ufetch secrets set`

Enregistre une valeur secrète, lue sur l’entrée standard.

**Arguments**

- `name` : Nom de la variable secrète.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]
- `-e`, `--environment <environment>` : Nom ou identifiant de l’environnement. Par défaut, l’environnement actif.
- `--from-env <from-env>` : Lit la valeur dans cette variable du système.
- `--team` : Utilise le fichier chiffré partagé avec l’équipe.

### `ufetch secrets delete`

Supprime une valeur secrète.

**Arguments**

- `name` : Nom de la variable secrète.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]
- `-e`, `--environment <environment>` : Nom ou identifiant de l’environnement. Par défaut, l’environnement actif.
- `--team` : Utilise le fichier chiffré partagé avec l’équipe.

### `ufetch secrets recipients list`

Affiche votre clé publique et les destinataires.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch secrets recipients add`

Ajoute un destinataire et chiffre de nouveau les secrets d’équipe.

**Arguments**

- `name` : Nom de la personne.
- `public-key` : Clé publique de la personne, qui commence par age1.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

### `ufetch secrets recipients remove`

Retire un destinataire et chiffre de nouveau les secrets d’équipe.

**Arguments**

- `public-key` : Clé publique de la personne, qui commence par age1.

**Options**

- `-c`, `--collection <collection>` : Collection : un dossier ou un nom connu. [.]

<!-- /options -->
