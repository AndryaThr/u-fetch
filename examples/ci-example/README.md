# Exemple CI

Petite collection `shop` accompagnée des trois recettes de `apps/docs/content/*/docs/ci/`.

```bash
ufetch run ./shop -e ci --reporter-junit-export junit.xml
```

Le backend de test local doit écouter sur `http://127.0.0.1:4010` (`cd tests/server && npm start`).
