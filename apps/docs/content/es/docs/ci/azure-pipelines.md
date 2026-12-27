# Azure Pipelines

```yaml
trigger:
  - main
pool:
  vmImage: ubuntu-latest
variables:
  UFETCH_VERSION: 0.1.0
steps:
  - script: |
      curl -fsSL "https://u-fetch.herilanto.com/downloads/$UFETCH_VERSION/ufetch-cli-$UFETCH_VERSION-linux-x64-musl.tar.gz" | tar -xzf -
      ./ufetch run ./shop -e ci --reporter-junit-export junit.xml
    displayName: Ejecutar la colección
    env:
      API_KEY: $(API_KEY)
  - task: PublishTestResults@2
    condition: always()
    inputs:
      testResultsFormat: JUnit
      testResultsFiles: junit.xml
```

Use `Cache@2` para guardar `~/.local/share/u-fetch` e mantener el historial y la base local entre ejecuciones.
