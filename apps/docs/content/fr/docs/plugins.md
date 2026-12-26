---
summary: Ajoutez une authentification, un format, un générateur de code ou une fonction. Un plugin tourne isolé et n’atteint que ce que vous avez accordé.
badge: desktop
next: plugin-guide.md, cli/plugins.md, scripts.md
---

# Plugins

Un plugin ajoute à u-fetch une authentification, un format d’import ou d’export, un générateur de code ou une fonction utilisable dans les variables.

## Installer

1. Ouvrez une collection, puis l’outil **Plugins**.
2. Cliquez sur **Installer une archive…** (un fichier ZIP) ou **Installer un dossier…**.
3. Lisez les accès demandés, puis cliquez sur **Accorder et installer**.
4. Cochez **Actif dans toutes les collections** ou **Actif dans cette collection**.

L’activation dans une collection est écrite dans son fichier `ufetch.yaml` et se partage avec elle. Chaque personne doit tout de même installer le plugin : une collection ne peut pas l’installer à sa place.

Dans un terminal, utilisez [`ufetch plugins`](cli/plugins.md).

## Utiliser

- **Authentification** : dans l’onglet **Auth**, choisissez **Plugin**, puis le plugin. Ses réglages s’écrivent en JSON et peuvent contenir des variables. Le plugin voit la méthode, l’adresse, les en-têtes et le corps, sauf un formulaire avec fichiers ou un corps lu dans un fichier.
- **Import** : un fichier qu’u-fetch ne reconnaît pas est proposé aux plugins actifs dans toutes les collections.
- **Export** : le format apparaît dans la liste de l’export. Le plugin reçoit les requêtes et leurs dossiers ; ce qu’il ne reçoit pas (authentification, scripts, environnements…) est indiqué après l’export.
- **Génération de code** : le générateur apparaît dans la liste de **Coder en…**. Les secrets sont masqués avant de lui être transmis.
- **Fonction** : écrivez `{{fn:nom argument}}` là où une variable est acceptée, par exemple `{{fn:upper bonjour}}`. Séparez les arguments par des espaces, entourez de guillemets un argument qui en contient, et écrivez `$nom` pour passer la valeur d’une variable : `{{fn:sign "GET /items" $apiKey}}`.

## Sécurité

Un plugin s’exécute à l’écart du reste de votre ordinateur. Il ne peut lire un fichier, une variable d’environnement ou contacter un serveur que si vous l’avez accordé, et il est arrêté s’il calcule trop longtemps ou demande trop de mémoire. Un plugin d’authentification ne peut pas envoyer votre requête vers un autre serveur sans cet accord.

Il reçoit en revanche les données qu’il traite. Avec un accès réseau, il peut les envoyer aux serveurs accordés : installez seulement des plugins dont vous connaissez l’auteur.

Les requêtes faites par un plugin n’utilisent pas le proxy ni les certificats réglés dans u-fetch.

## Écrire un plugin

Un plugin est un composant WebAssembly et un fichier `plugin.yaml`. Le SDK Rust et son modèle de projet donnent un point de départ pour chaque type :

```bash
cargo generate --git https://github.com/AndryaThr/u-fetch crates/uf-plugin-sdk/template
```

```yaml
id: signature
name: Signature maison
version: 1.0.0
kind: auth # auth, importer, exporter, codegen ou template-fn
permissions:
  - network:auth.exemple.test
  - files:cache
  - env:SIGNATURE_KEY
```

`files:` donne la lecture et l’écriture d’un dossier. Un chemin relatif part du dossier de données du plugin, supprimé avec lui.
