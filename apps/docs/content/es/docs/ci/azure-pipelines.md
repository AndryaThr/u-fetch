# uFetch en Azure Pipelines

```yaml
trigger:
  - main
pool:
  vmImage: ubuntu-latest
steps:
  - script: |
      curl -fsSL "$UFETCH_URL" -o ufetch && chmod +x ufetch
      ./ufetch run ./shop -e ci --reporter-junit-export junit.xml
    displayName: Ejecutar la colección
    env:
      UFETCH_URL: $(UFETCH_URL)
      API_KEY: $(API_KEY)
  - task: PublishTestResults@2
    condition: always()
    inputs:
      testResultsFormat: JUnit
      testResultsFiles: junit.xml
```

Use `Cache@2` para guardar `~/.local/share/u-fetch` e mantener el historial y la base local entre ejecuciones.
