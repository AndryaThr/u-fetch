# 38 : Scan de secrets

**Phase** P2 · **Statut** à faire · **Dépend de** 15, 21

## But
Détecter jetons, clés et mots de passe avant qu'ils partent dans git : dans l'UI (commit bloqué), en hook pre-commit et en CI (`ufetch scan`, code 1).

## À construire

### Moteur (`crates/uf-git/src/scan.rs`, logique portable)
- Règles par motif : AWS (`AKIA…`, clé secrète), GitHub (`ghp_`, `gho_`, `github_pat_`), GitLab (`glpat-`), Slack (`xox[abpr]-`), Stripe (`sk_live_`, `rk_live_`), Google (`AIza`), JWT (`eyJ…\.eyJ…\.`), clés privées PEM (`-----BEGIN … PRIVATE KEY-----`), etc. Table `rules.rs` (`id`, regex, description traduite). Inspirer la liste de gitleaks (licence MIT) en citant la source.
- Entropie de Shannon sur les chaînes longues (≥ 20 caractères) dans `value`, `headers`, `body`, `auth`, variables ; seuils par alphabet (base64, hex).
- Ignorer les valeurs qui sont des templates (`{{var}}`) et les variables `secret: true` sans valeur.
- `scan(files) -> Vec<Finding { path, line, column, rule, fingerprint /*sha256(rule+valeur)*/ }>`.
- Faux positifs : `ufetch.yaml > secretScan.allow: [<empreinte>]` (ajouter au `Manifest`).

### Intégration
- Avant commit (plan 21) : scan des fichiers indexés ; commit bloqué si résultat ; action « convertir en variable secrète » : la valeur part au trousseau (plan 15), le fichier reçoit `{{nom}}` et la variable `secret: true` dans l'environnement choisi.
- Paramètre `git.scanBeforeCommit` (true par défaut).
- `ufetch scan [chemins] [--staged]` (plan 34) : code 1 si un secret est trouvé ; utilisable dans le hook pre-commit de la collection (`cargo xtask hooks` du dépôt u-fetch peut aussi l'appeler sur ses fixtures).

## Tests
- Corpus `tests/corpus/secrets/positives/` (100 % détectés) et `negatives/` (faux positifs connus : UUID, hashes git, URL, base64 courts) qui passent.
- Conversion : valeur retirée du fichier, présente dans le `MemSecretStore`.
- Hook : `git commit` bloqué dans un dépôt de test.

## Critères d'acceptation
- [ ] Le corpus de secrets de test est détecté à 100 % ; le corpus de faux positifs connus passe.
- [ ] La conversion en variable secrète retire la valeur du fichier et la place dans le trousseau.
- [ ] `ufetch scan` en hook bloque le commit.
