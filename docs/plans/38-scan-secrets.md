# 38 : Scan de secrets

> Garde-fou avant commit : jetons, clés et mots de passe détectés avant de partir dans git. Disponible aussi en hook git et en CI.

**Phase :** P2 · **Dépend de :** [15](15-secrets.md), [21](21-git-base.md)

## Périmètre
- **Motifs connus** : AWS, GitHub, GitLab, Slack, Stripe, Google, JWT, clés privées PEM, etc.
- **Entropie** pour les chaînes longues dans `value`, `headers` et `body`.
- Liste d'autorisations `ufetch.yaml > secretScan.allow` (empreintes) pour les faux positifs.
- **Dans l'UI** : un commit qui contient un secret présumé est bloqué ; l'app propose de **convertir la valeur en variable secrète** (plan 15). Paramètre « scan avant commit » activé par défaut.
- **`ufetch scan`** : utilisable comme hook pre-commit et en CI (code 1 si un secret est trouvé).

## Critères d'acceptation
- [ ] Le corpus de secrets de test est détecté à 100 % ; le corpus de faux positifs connus passe.
- [ ] La conversion en variable secrète retire la valeur du fichier et la place dans le trousseau.
- [ ] `ufetch scan` en hook bloque le commit.
