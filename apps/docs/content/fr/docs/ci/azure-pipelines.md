# uFetch dans Azure Pipelines

```yaml
trigger:
  - main
pool:
  vmImage: ubuntu-latest
steps:
  - script: |
      curl -fsSL "$UFETCH_URL" -o ufetch && chmod +x ufetch
      ./ufetch run ./shop -e ci --reporter-junit-export junit.xml
    displayName: Lancer la collection
    env:
      UFETCH_URL: $(UFETCH_URL)
      API_KEY: $(API_KEY)
  - task: PublishTestResults@2
    condition: always()
    inputs:
      testResultsFormat: JUnit
      testResultsFiles: junit.xml
```

Mettez `~/.local/share/u-fetch` en cache avec `Cache@2` pour garder l’historique et la base locale entre deux exécutions.
