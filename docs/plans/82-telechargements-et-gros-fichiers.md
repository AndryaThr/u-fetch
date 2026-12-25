# 82 : Téléchargements et gros fichiers

**Phase** P9 · **Statut** à faire · **Dépend de** 13, 17, 18 · Issu du plan 78

## But
Recevoir et enregistrer de gros fichiers, sur le bureau et sur le web, sans coupure ni surprise.

Aujourd'hui, un lien de téléchargement est traité comme une requête ordinaire : la réponse est reçue en entier, puis enregistrée à la main.

## Avertissement avant un gros fichier
- [ ] Quand la taille annoncée (`Content-Length`) dépasse un seuil réglable, 100 Mo par défaut, la réception se met en pause dès les en-têtes et un avertissement s'affiche : nom, type et taille du fichier.
- [ ] Trois choix : « Enregistrer dans un fichier », « Recevoir quand même », « Annuler ». Sur le web, l'avertissement donne aussi la place libre du navigateur, et le dit si elle ne suffit pas.
- [ ] Taille non annoncée : le même avertissement s'affiche quand la quantité reçue passe le seuil.
- [ ] Le temps passé devant l'avertissement ne compte pas dans le délai de la requête.
- [ ] Aucun avertissement là où personne ne peut répondre : `ufetch`, automatisations, tests de charge.

## Délai
- [ ] Le délai par défaut (30 s) ne coupe plus un fichier qui arrive encore : une fois les en-têtes reçus, il ne compte que le temps sans aucune donnée. Un délai choisi par l'utilisateur garde son sens actuel, la durée totale.
- [ ] L'erreur de délai dit combien a été reçu et mène au réglage.

## Réception et enregistrement
- [ ] « Envoyer et enregistrer » : écrit directement dans le fichier choisi, sans garder la réponse en mémoire.
- [ ] Avancement : quantité reçue, total s'il est connu, débit, temps restant.
- [ ] Nom proposé : `Content-Disposition` (`filename*` puis `filename`), sinon la fin de l'URL, sinon `response` avec l'extension du type. Les chemins et les caractères interdits sont retirés du nom reçu.
- [ ] Après une annulation ou une coupure, ce qui a été reçu reste consultable et enregistrable, marqué « incomplet ». La réception reprend si le serveur l'accepte (`Range` avec `If-Range`) ; sinon elle recommence, et l'interface le dit.

## Mémoire et disque
- [ ] Une grosse réponse n'est plus relue en entier à la fin : l'historique n'en lit que ce qu'il garde (1 Mo), la décompression se fait par morceaux. Au-delà d'une limite, les scripts et les tests reçoivent un message clair à la place du body.
- [ ] Au démarrage, les dossiers `bodies-*` laissés par une application tuée sont supprimés ; ceux d'une application encore ouverte sont gardés.

## Affichage
- [ ] Une réponse binaire s'ouvre sur une fiche (nom, type, taille, « Enregistrer ») au lieu d'un texte illisible ; la vue « Hex » parcourt tout le fichier.
- [ ] Aperçu des images et des PDF, sans script ni accès au réseau.
- [ ] Les flux de texte sans événements (NDJSON, texte envoyé par morceaux) s'affichent au fil de l'eau ; un flux sans fin se lit et s'arrête en gardant ce qui est arrivé.

## Vérifications
- [ ] Serveur de test : fichier de taille choisie, avec et sans `Content-Length`, lent, coupé en route, avec reprise, et flux sans fin ; chaque route est appelée dans `examples/demo`.
- [ ] Un fichier de 2 Go s'enregistre sur le bureau et sur le web avec une mémoire stable, et son empreinte est la bonne.
- [ ] Aide mise à jour dans les trois langues.

## Décisions
- **Gros fichiers** : l'avertissement vient avant toute autre mesure ; rien de volumineux n'est reçu sans accord. Le seuil se règle, et 0 le désactive.
