# GitHub Actions

Ejecute una colección en un job, falla si un test falla y publica el informe JUnit. El comando es un solo archivo estático, tomado de la [página de descargas](/downloads/): ajuste `UFETCH_VERSION` a la versión deseada.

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
      - name: Instalar ufetch
        run: curl -fsSL "https://u-fetch.herilanto.com/downloads/$UFETCH_VERSION/ufetch-cli-$UFETCH_VERSION-linux-x64-musl.tar.gz" | tar -xzf -
      - uses: actions/cache@v4
        with:
          path: ~/.local/share/u-fetch
          key: ufetch-${{ hashFiles('shop/ufetch.yaml') }}
      - name: Ejecutar la colección
        run: ./ufetch run ./shop -e ci --reporter-junit-export junit.xml --env-var-from-env apiKey=API_KEY
        env:
          API_KEY: ${{ secrets.API_KEY }}
      - uses: actions/upload-artifact@v4
        if: always()
        with:
          name: ufetch-report
          path: junit.xml
```

Un perfil (`ufetch run -p ci.profile.yaml`) mantiene las opciones fuera del workflow. El código de salida 1 indica una aserción fallida.
