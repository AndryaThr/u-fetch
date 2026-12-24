# uFetch in Azure Pipelines

```yaml
trigger:
  - main
pool:
  vmImage: ubuntu-latest
steps:
  - script: |
      curl -fsSL "$UFETCH_URL" -o ufetch && chmod +x ufetch
      ./ufetch run ./shop -e ci --reporter-junit-export junit.xml
    displayName: Run the collection
    env:
      UFETCH_URL: $(UFETCH_URL)
      API_KEY: $(API_KEY)
  - task: PublishTestResults@2
    condition: always()
    inputs:
      testResultsFormat: JUnit
      testResultsFiles: junit.xml
```

Cache `~/.local/share/u-fetch` with `Cache@2` to keep the history and local database between runs.
