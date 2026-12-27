# GitHub Actions

Lancez une collection dans un job, échouez en cas de test rouge et publiez le rapport JUnit. La commande est un seul fichier statique, pris sur la [page de téléchargement](/downloads/) : réglez `UFETCH_VERSION` sur la version voulue.

```yaml
name: ufetch
on: [push, pull_request]
jobs:
  api-tests:
    runs-on: ubuntu-latest
    env:
      UFETCH_VERSION: 0.1.0
    steps:
      - uses: actions/checkout@v4
      - name: Installer ufetch
        run: curl -fsSL "https://u-fetch.herilanto.com/downloads/$UFETCH_VERSION/ufetch-cli-$UFETCH_VERSION-linux-x64-musl.tar.gz" | tar -xzf -
      - uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Lancer la collection
        run: ./ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

Un profil (`ufetch run -p ci.profile.yaml`) garde les options hors du workflow. Un code de sortie 1 signale une assertion en échec.
