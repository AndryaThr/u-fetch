# 82 : Téléchargements et gros fichiers

**Phase** P9 · **Statut** fait · **Dépend de** 13, 17, 18 · Issu du plan 78

## But
Recevoir et enregistrer de gros fichiers, sur le bureau et sur le web, sans coupure ni surprise.

Aujourd'hui, un lien de téléchargement est traité comme une requête ordinaire : la réponse est reçue en entier, puis enregistrée à la main.

## Avertissement avant un gros fichier
- [x] Quand la taille annoncée (`Content-Length`) dépasse un seuil réglable, 100 Mo par défaut, la réception se met en pause dès les en-têtes et un avertissement s'affiche : nom, type et taille du fichier.
- [x] Trois choix : « Enregistrer dans un fichier », « Recevoir quand même », « Annuler ». Sur le web, l'avertissement donne aussi la place libre du navigateur, et le dit si elle ne suffit pas.
- [x] Taille non annoncée : le même avertissement s'affiche quand la quantité reçue passe le seuil.
- [x] Le temps passé devant l'avertissement ne compte pas dans le délai de la requête.
- [x] Aucun avertissement là où personne ne peut répondre : `ufetch`, automatisations, tests de charge.

## Délai
- [x] Le délai par défaut (30 s) ne coupe plus un fichier qui arrive encore : une fois les en-têtes reçus, il ne compte que le temps sans aucune donnée. Un délai choisi par l'utilisateur garde son sens actuel, la durée totale.
- [x] L'erreur de délai dit combien a été reçu et mène au réglage.

## Réception et enregistrement
- [x] « Envoyer et enregistrer » : écrit directement dans le fichier choisi, sans garder la réponse en mémoire.
- [x] Avancement : quantité reçue, total s'il est connu, débit, temps restant.
- [x] Nom proposé : `Content-Disposition` (`filename*` puis `filename`), sinon la fin de l'URL, sinon `response` avec l'extension du type. Les chemins et les caractères interdits sont retirés du nom reçu.
- [x] Après une annulation ou une coupure, ce qui a été reçu reste consultable et enregistrable, marqué « incomplet ». La réception reprend si le serveur l'accepte (`Range` avec `If-Range`) ; sinon elle recommence, et l'interface le dit.

## Mémoire et disque
- [x] Une grosse réponse n'est plus relue en entier à la fin : l'historique n'en lit que ce qu'il garde (1 Mo), la décompression se fait par morceaux. Au-delà d'une limite, les scripts et les tests reçoivent un message clair à la place du body.
- [x] Au démarrage, les dossiers `bodies-*` laissés par une application tuée sont supprimés ; ceux d'une application encore ouverte sont gardés.

## Affichage
- [x] Une réponse binaire s'ouvre sur une fiche (nom, type, taille, « Enregistrer ») au lieu d'un texte illisible ; la vue « Hex » parcourt tout le fichier.
- [x] Aperçu des images et des PDF, sans script ni accès au réseau.
- [x] Les flux de texte sans événements (NDJSON, texte envoyé par morceaux) s'affichent au fil de l'eau ; un flux sans fin se lit et s'arrête en gardant ce qui est arrivé.

## Vérifications
- [x] Serveur de test : fichier de taille choisie, avec et sans `Content-Length`, lent, coupé en route, avec reprise, et flux sans fin ; chaque route est appelée dans `examples/demo`.
- [x] Un fichier de 2 Go s'enregistre sur le bureau et sur le web avec une mémoire stable, et son empreinte est la bonne.
- [x] Aide mise à jour dans les trois langues.

## Décisions
- **Gros fichiers** : l'avertissement vient avant toute autre mesure ; rien de volumineux n'est reçu sans accord. Le seuil se règle, et 0 le désactive.
- **Quand la question est posée** : au premier octet du body, pour une réponse 2xx d'un envoi fait dans l'interface. Une réponse d'erreur s'affiche toujours et n'est jamais écrite dans le fichier choisi.
- **« Envoyer et enregistrer »** passe par la même question, avec un seuil nul : un seul chemin pour choisir le fichier.
- **Écriture** : dans un `.part` à côté du fichier choisi, renommé à la fin ; un fichier existant n'est jamais remplacé par un morceau.
- **Reprise** : il faut un `ETag` fort ou un `Last-Modified` (`ETag` seul dans le navigateur) et un body sans encodage. Une reprise refusée garde le début reçu.
- **Délais** : le délai par défaut compte le silence après les en-têtes ; un délai choisi compte la durée totale, sans le temps passé devant la question.
- **Scripts et tests** : 32 Mo au plus. Au-delà, ou si la réponse est allée dans un fichier, ils reçoivent un message clair ; ils ne tournent pas sur une réponse incomplète.
- **Texte au fil de l'eau** : après 300 ms, et seulement la fin du texte.
- **PDF** : dessiné par pdf.js, sans script ni réseau, jusqu'à 100 Mo ; les aperçus intégrés des navigateurs n'existent pas dans toutes les fenêtres de bureau.
- **Relais** : tout passe par morceaux, au rythme du navigateur ; une réponse coupée finit par une erreur, jamais par une fin normale.
- **Mesures (2 Go, empreinte ou contenu vérifié)** : moteur natif, celui du bureau, 11 Mo de mémoire ; relais 30 Mo ; onglet du navigateur en plateau sous 500 Mo.
- **Hors sujet** : `ufetch send` lit encore la réponse entière en mémoire, car il l'écrit dans son rapport.
