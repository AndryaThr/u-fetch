# `ufetch mcp`

Donne aux agents IA (Claude Code, Claude Desktop, etc.) l’accès à vos collections par le protocole [MCP](https://modelcontextprotocol.io) : lire les requêtes, les envoyer, lancer des automatisations. Tout reste sur votre ordinateur, et les valeurs secrètes ne sont jamais montrées à l’agent.

```bash
claude mcp add shop -- ufetch mcp --workspace ./shop
ufetch mcp --workspace ./shop --mode read-only
ufetch mcp --http --port 7341
```

Dans la configuration du client :

```json
{
  "mcpServers": {
    "shop": { "command": "ufetch", "args": ["mcp", "--workspace", "/path/to/shop"] }
  }
}
```

## Droits

- `read-only` : lister et lire, sans rien envoyer.
- `execute` (par défaut) : envoyer aussi les requêtes et lancer les automatisations.
- `write` : créer, modifier et supprimer aussi des fichiers, avec votre accord à chaque fois.

La section `mcp` de `ufetch.yaml` précise ces droits ; `--mode` passe devant.

```yaml
mcp:
  mode: execute
  environments: [Dev, Staging]
  readOnlyEnvironments: [Staging]
  allowedHosts: [api.example.com]
  confirm: [write, delete, protected]
```

- Un environnement protégé n’est ouvert aux agents que si `environments` le cite.
- Dans un environnement en lecture seule, seuls GET, HEAD et OPTIONS partent.
- Une requête écrite ou modifiée par un agent ne joint que les hôtes de vos environnements, `localhost` et `allowedHosts`.
- Tant que la collection n’est pas approuvée, cette section peut réduire les droits, pas les étendre.

## Spécifications

Un fichier OpenAPI ou AsyncAPI du dossier `specs/` est aussi ouvert aux agents : `check_spec` le relit, et `sync_from_spec` (mode `write`) reporte ses changements dans les requêtes, sans toucher aux scripts ni aux exemples.

## HTTP

`--http` écoute sur `127.0.0.1` et affiche l’adresse et un jeton, qui change à chaque démarrage. Les pages web sont refusées. L’application propose le même serveur dans ses paramètres.

## Options

<!-- options -->

Laisse des agents IA lister et envoyer les requêtes d’une collection, comme serveur MCP.

**Options**

- `-w`, `--workspace <workspace>` : Collection à exposer : un dossier ou un nom connu. Répétable. Par défaut, le dossier courant. [.]
- `--mode <read-only|execute|write>` : Ce que les agents peuvent faire. Par défaut, la section « mcp » de ufetch.yaml, sinon execute.
- `--http` : Écoute sur 127.0.0.1 au lieu de l’entrée et de la sortie standard.
- `--port <port>` : Port du mode HTTP. 0 en choisit un libre. [7341]
- `--env-var <env-var>` : Donne une variable d’environnement de la requête : nom=valeur. Répétable.
- `--env-var-from-env <env-var-from-env>` : Donne une variable secrète depuis une variable du système : nom=VARIABLE. Répétable.
- `--trust` : Autorise les scripts pour cette exécution seulement.

<!-- /options -->
