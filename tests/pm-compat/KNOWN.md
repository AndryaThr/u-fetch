# Écarts connus de `pm-compat` (plans 26 et 65)

154 groupes de cas, tous verts, seuil 99 %. Onze d'entre eux
(`cases/oracle.yaml`) comparent notre bac à sable à celui de Postman : leurs
réponses attendues ont été produites par `postman-sandbox`, pas écrites à la
main.

Les écarts restants, volontaires ou sans effet sur un script Postman :

- **En plus chez nous** : `pm.vault`, `pm.require`, `pm.request.id` et `name`,
  `pm.info.iteration`, `crypto`, `performance`, `queueMicrotask`,
  `util.types`, `util.promisify`, `path.parse`.
- **`Intl` et les formats de date par langue** (`toLocaleDateString("fr")`…) :
  QuickJS ne les a pas. `moment` les couvre.
- **`backbone` et `fs`** : absents (dans Postman, `fs` est un objet vide).
- **Bibliothèques distantes** (`npm:`, `jsr:`) et API du compte Postman
  (moniteurs, éléments privés) : hors du produit, qui marche sans réseau.
- **`pm.cookies.jar()`** agit sur les cookies de la collection, sans liste de
  domaines autorisés, et n'est pas disponible dans un test de charge.
- **`postman-collection`** décode les réponses latines et UTF-8, pas les jeux de
  caractères asiatiques.

Ajouter un cas écrit à la main : une entrée dans `cases/*.yaml`. Ajouter une
comparaison à Postman : une expression dans `oracle.txt`, puis
`node tests/pm-compat/oracle.mjs` (après `cargo xtask e2e --newman`, qui installe
le bac à sable). Lancer : `cargo test -p uf-script --test pm_compat -- --nocapture`.
