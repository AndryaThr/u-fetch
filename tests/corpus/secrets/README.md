# Corpus du scan de secrets (plan 38)

Fichiers volontairement fautifs (`positives/`) ou sûrs (`negatives/`), lus par
les tests de `crates/uf-git/src/scan.rs`. Le nom d'un positif (avant le premier
point) est la règle qui doit le détecter. Les règles explicites s'inspirent de
gitleaks (https://github.com/gitleaks/gitleaks, licence MIT). Les valeurs sont
fictives ; ne jamais les réutiliser.
