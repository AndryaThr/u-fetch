# 38 : Scan de secrets

**Phase** P2 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 15, 21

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
- [x] Le corpus de secrets de test est détecté à 100 % ; le corpus de faux positifs connus passe.
- [x] La conversion en variable secrète retire la valeur du fichier et la place dans le trousseau.
- [x] `ufetch scan` en hook bloque le commit.

## Écarts (implémentation)
- Moteur : `uf-git::scan` (`scan`, `scan_allowed`, `scan_hits`) + table `rules.rs` (22 règles inspirées de gitleaks, licence MIT reproduite dans `crates/uf-git/LICENSE-GITLEAKS.txt`). L'entropie de Shannon (longueur ≥ 20) ne s'applique qu'aux scalaires YAML sous `value`, `headers`, `body`, `auth` ou `variables` : seuil 4,5 pour l'alphabet base64 et 3,0 pour l'hexadécimal ; UUID, empreintes MD5/SHA et exemples de documentation sont ignorés. Les templates (`{{…}}`) et les variables `secret: true` sans valeur sont sautés.
- `Finding` ne contient jamais la valeur : l'empreinte est le SHA-256 hexadécimal de `rule + valeur`. L'allowlist du manifeste (`secretScan.allow`, type `SecretScan`) filtre en dernier, après le dédoublonnage des chevauchements : une règle explicite exemptée masque aussi la détection d'entropie correspondante.
- `git.scanBeforeCommit` vit dans `GitSettings` (true par défaut). Le branchement est dans `uf_core::secret_scan::commit_checked`, appelé par l'IPC `git_commit` : il scanne l'index et renvoie `git-secret-scan` (argument `count`) sans appeler git. IPC ajoutés : `secret_scan`, `secret_scan_allow`, `secret_convert` (types `Finding`, `ScanReport`, `Converted`).
- Conversion : nom suggéré par la règle, suffixe `_2`… en cas de collision ; la variable `secret: true` sans valeur est ajoutée à l'environnement existant (id ou nom), la valeur va au trousseau personnel (`SecretStore`). Le fichier reçoit `{{nom}}` (entre guillemets si le scalaire était nu) et la conversion est refusée (`secret-scan-stale`) si la détection ne correspond plus. Pas de conversion vers un secret d'équipe `age`.
- CLI : `ufetch scan [chemins]… [--staged]` ; `--staged` lit l'index (`git diff --cached`, ajouts/modifications/renommages, binaires et non-UTF-8 ignorés) et accepte un filtre de chemins ; sans lui, parcours récursif (dossiers `.git`, `node_modules`, `.ufetch`, `exports`, `target`, `dist`, `build` exclus). Sortie humaine `chemin:ligne:colonne règle — description [empreinte]`, JSON `{ findings, files }` ; code 1 si détection, valeur jamais affichée. Limite : en `--staged`, les chemins sont relatifs à la racine du dépôt (pas de la collection si elle est dans un sous-dossier).
- UI : section « Secrets » du dialogue Git (détections de l'index, Autoriser, environnement, nom facultatif, Convertir), erreur `git-secret-scan` visible sur le commit. `cargo xtask hooks` ajoute au pre-commit le contrôle du corpus (négatifs muets, positifs détectés) ; la doc CLI (`apps/docs/content/*/docs/cli/scan.md`) donne le hook `ufetch scan --staged`. Non vérifié : Linux et l'application lancée à la main.
