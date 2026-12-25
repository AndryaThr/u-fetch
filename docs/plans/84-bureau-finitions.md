# 84 : Application de bureau, corrections et finitions

**Phase** P9 · **Statut** à faire · **Dépend de** 77, 78 · Issu du plan 78

## But
Corriger les défauts apparus avec la refonte des thèmes, et rendre l'interface plus souple et moins sèche. La première correction passe avant tout le reste : elle bloque tous les réglages.

## Corrections
- [ ] Le changement de mode échoue avec « Field “general.colorScheme” is invalid: string expected. ». Cause : un `settings.yaml` écrit avant ce plan contient l'ancienne forme (`light` et `dark`). Elle est convertie à la lecture et au contrôle, mais pas dans le texte réécrit : `update` (`crates/uf-core/src/settings.rs`) refuse alors toute modification, pas seulement le mode, jusqu'à ce qu'un schéma soit choisi. Convertir avant d'écrire, et de même à l'export et à l'import.
- [ ] Tests : avec un ancien fichier, changer le mode, changer un autre réglage, réinitialiser, exporter et importer.
- [ ] Éditeur de schémas de couleurs : les noms des couleurs (`bg-subtle`, `method.get`, `string`…) s'affichent en code brut. Leur donner un nom traduit, avec l'identifiant en infobulle ; de même dans les alertes de contraste. « (copie) » et le nom proposé par défaut suivent aussi la langue.
- [ ] Un test échoue si une couleur n'a pas de nom dans l'une des trois langues.

## Onglets
- [ ] Les onglets se réordonnent par glisser-déposer, avec un repère à l'endroit du dépôt. L'ordre est gardé au redémarrage ; les onglets épinglés restent entre eux. Bureau seulement.
- [ ] Même action au clavier et dans le clic droit : déplacer à gauche, déplacer à droite.

## Apparence
- [ ] Arrondi des bordures réglable, de 0 à 16 px, avec aperçu ; il s'applique aux boutons, champs, cartes et fenêtres.
- [ ] Espace entre les zones réglable, de 0 à 16 px, avec aperçu.
- [ ] Les deux partent de la valeur du style choisi (« Automatique ») et se réinitialisent.
- [ ] Langue choisie dans une liste déroulante, sur le bureau et sur le web.

## Animations
- [ ] Quelques transitions courtes (100 à 200 ms) : ouverture des fenêtres et des menus, dossiers de l'arbre, onglets ouverts, fermés ou déplacés, volets repliés, arrivée de la réponse, messages. Bureau seulement.
- [ ] Rien ne retarde une action ni ne bouge pendant la saisie ou le défilement ; aucune animation si le système demande de les réduire.
