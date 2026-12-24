# uFetch dans GitHub Actions

Lancez une collection dans un job, échouez en cas de test rouge et publiez le rapport JUnit. Le CLI est un binaire statique ; le job ci-dessous le construit (l’image Docker et la release arrivent aux plans 69 et 70).

```yaml
name: ufetch
on: [push, pull_request]
jobs:
  api-tests:
    runs-on: ubuntu-latest
    steps:
      - uses: actions/checkout@v4
      - name: Construire ufetch
        run: cargo build --locked --profile release-cli -p ufetch
      - uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Lancer la collection
        run: ./target/release-cli/ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

Un profil (`ufetch run -p ci.profile.yaml`) garde les options hors du workflow. Un code de sortie 1 signale une assertion en échec.
