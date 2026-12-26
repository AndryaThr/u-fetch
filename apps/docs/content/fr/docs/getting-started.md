---
summary: Installez u-fetch, envoyez une requête, puis gardez-la dans une collection que votre équipe peut partager. Comptez dix minutes. Cochez chaque étape au passage : votre avancement reste dans ce navigateur.
next: requests.md, scripts.md, automations.md, import-export.md
---

# Démarrage rapide

:::prerequisites

- Un ordinateur sous Windows ou Linux. Pour essayer sans rien installer, ouvrez la [version web](web.md) : les quatre premières étapes y marchent aussi.
- [Git](https://git-scm.com/downloads), seulement pour la dernière étape.

:::

:::steps

### Installer u-fetch

:::tabs

### Windows

Téléchargez l’installeur depuis la [page des téléchargements](/fr/downloads/) et lancez-le. L’archive portable ne demande aucune installation : extrayez-la et ouvrez `u-fetch.exe`.

### Linux

Téléchargez le paquet de votre distribution depuis la [page des téléchargements](/fr/downloads/), puis :

```sh
sudo apt install ./u-fetch.deb   # Debian, Ubuntu
sudo dnf install ./u-fetch.rpm   # Fedora
```

:::

### Créer une collection

Sur l’écran d’accueil, choisissez **Nouvelle collection**, donnez-lui un nom et un dossier. La collection est ce dossier : u-fetch y écrit un fichier `ufetch.yaml`, et un petit fichier par requête.

### Envoyer votre première requête

1. À côté du nom de la collection, appuyez sur **+**, puis sur **Nouvelle requête**. Appelez-la `Users`.
2. Saisissez cette adresse :

```text
https://jsonplaceholder.typicode.com/users
```

3. Appuyez sur **Envoyer**, ou sur `Ctrl+Entrée`.

La réponse s’affiche dessous : son statut, sa durée, ses en-têtes et son contenu.

:::tip

`Ctrl+K` ouvre la palette de commandes. Elle retrouve chaque outil, requête et paramètre.

:::

### Mettre le serveur dans un environnement

Plutôt que de répéter l’adresse du serveur, nommez-la une fois.

1. Ouvrez **Variables et environnements**, dans la barre de gauche.
2. Créez un environnement appelé `Test`, avec une variable `baseUrl` qui vaut `https://jsonplaceholder.typicode.com`.
3. Choisissez `Test` en haut de la requête, et changez son adresse en `{{baseUrl}}/users`.

Avec un second environnement, les mêmes requêtes vont vers un autre serveur. Survolez une variable pour voir sa valeur.

### Vérifier la réponse automatiquement

Dans l’onglet **Scripts** de la requête, sous **Post-response**, écrivez :

```js
pm.test("dix utilisateurs", () => {
  pm.expect(pm.response.json()).to.have.lengthOf(10);
});
```

Envoyez de nouveau : l’onglet **Tests** de la réponse montre le résultat. Si u-fetch vous demande d’approuver les scripts de la collection, lisez-les, puis acceptez.

### Partager la collection avec git

1. Ouvrez **Git**, dans la barre de gauche.
2. Dans les distants, ajoutez l’adresse d’un dépôt vide de votre équipe.
3. Choisissez **Indexer tout**, écrivez un message, puis **Committer** et **Push**.

Vos collègues clonent le dépôt depuis l’écran d’accueil d’u-fetch. Les secrets n’y sont pas : ils restent dans le trousseau de chacun.

:::

:::success

Vous avez une collection qui se teste et se relit. Le même dossier s’exécute aussi dans un terminal, avec [`ufetch run`](cli/run.md).

:::
