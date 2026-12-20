# 08 : Paramètres

> Une section **Paramètres** pour les options générales : langue (en, fr, es), configuration par défaut des requêtes, éditeur, réponses, historique… Un fichier YAML documenté par un JSON Schema, modifiable dans l'UI, à la main ou par le CLI, en plusieurs niveaux superposés.

**Phase :** P1 (socle) · **Dépend de :** [06](06-i18n.md), [07](07-identite-visuelle.md) · Chaque plan ultérieur ajoute les paramètres de sa fonction.

## 1. Niveaux et priorité

Du plus faible au plus fort :

| Niveau | Où | Usage |
|---|---|---|
| Défauts intégrés | Dans le binaire | Valeurs de référence |
| Défauts de l'installation | `config\settings.default.yaml` (Windows) / `/etc/u-fetch/settings.yaml` (Linux) | Un administrateur fixe des valeurs pour le poste (proxy d'entreprise, CA interne…) |
| Utilisateur | `%APPDATA%\u-fetch\settings.yaml` / `~/.config/u-fetch/settings.yaml` ; localStorage dans la version web | Préférences personnelles |
| Collection | `ufetch.yaml > settings` (commité) | Valeurs partagées par l'équipe : **requêtes par défaut**, automatisations, runner ; jamais l'apparence |
| Dossier / requête / étape | Fichiers de la collection | Réglages propres à une requête ([03](03-format-fichiers.md)) |
| Ligne de commande | Options et profils du CLI ([33](33-cli-profils.md)) | Pour une exécution donnée |

Chaque paramètre affiche sa **valeur effective et sa provenance** (« 30 000 ms ← collection *mon-api* »), avec « revenir à la valeur héritée ».

## 2. Catégories livrées en P1

### Général
| Paramètre | Valeurs | Défaut |
|---|---|---|
| `language` | `en`, `fr`, `es` | Langue du système si disponible, sinon `en` |
| `theme`, `colorScheme.*`, `accentColor` | Voir [09](09-schemas-couleurs.md) | `system` |
| `density` | `compact` / `comfortable` | `comfortable` |
| `fonts.*` | Une police par zone ([07](07-identite-visuelle.md#3-polices-par-zone)) | Inter, JetBrains Mono, IBM Plex Mono, Cascadia Code |
| `startup` | rouvrir les dernières collections / gestionnaire de collections | rouvrir |
| `collections.defaultFolder`, `collections.openIn` | Voir [10](10-gestionnaire-collections.md) | `~/u-fetch/collections`, fenêtre courante |
| `confirmations` | fermeture d'un onglet modifié, suppression, envoi vers un environnement protégé | toutes activées |

### Requêtes par défaut
Valeurs utilisées par toute requête qui ne précise rien, et par le CLI.

| Paramètre | Défaut |
|---|---|
| `timeoutMs`, `connectTimeoutMs` | 30 000, 10 000 |
| `followRedirects`, `maxRedirects`, `keepMethodOnRedirect`, `authOnRedirect` | oui, 10, non, non |
| `verifyTls`, `tlsMinVersion` | oui, TLS 1.2 |
| `httpVersion` | `auto` (`1.1`, `2`, `3`) |
| `userAgent` | `u-fetch/<version>` |
| `defaultHeaders` | vide |
| `encodeUrl`, `cookieJar`, `decompress` | oui |
| `proxy` | `system` (réglages complets : plan [28](28-certificats-proxy.md)) |
| `dnsOverrides`, `ipPreference` | vide, `auto` |
| `maxResponseInMemoryMb` | 1 (au-delà, body sur disque) |

### Autres catégories P1
- **Éditeur :** taille, tabulation, retour à la ligne, **mode Vim**, fermeture des crochets, formatage JSON au collage.
- **Réponses :** vue par défaut, formatage automatique, seuil du visualiseur virtuel (5 Mo), scripts dans la preview HTML (désactivés).
- **Historique et données :** conservation, taille maximale, enregistrement des bodies, **enregistrement des valeurs secrètes (désactivé)**, emplacement, vidage du cache.
- **Git :** identité, branche par défaut, pull `merge`/`rebase`, **fetch automatique désactivé**.
- **Sécurité :** vérification des mises à jour (**désactivée**), masquage des secrets.
- **Raccourcis :** remappage complet, détection des conflits, jeux prédéfinis (u-fetch, façon VS Code, façon Postman).

Catégories ajoutées plus tard par leur plan : scripts (plan 25), automatisations et runner (plans 29 à 32), git avancé et scan (plans 36 et 37), serveur MCP (plan 51), proxy de capture (plan 60).

## 3. Stockage et outils
- **Un fichier YAML**, validé par `settings.schema.json` **généré depuis les types Rust** (`schemars`), installé dans `schemas/` et publié sur le site. Avec `$schema`, le fichier s'édite à la main avec autocomplétion.
- **L'écran est généré depuis le schéma** (groupes, libellés traduits, aides, valeurs permises), avec une recherche. Ajouter un paramètre ne demande pas d'écrire un formulaire.
- Import/export (YAML), réinitialisation par catégorie.
- **CLI :** `ufetch settings list|get|set|reset|edit|path --scope user|collection` (livré avec le CLI, plan 33 ; la logique est dans le cœur dès P1).
- Modification externe : rechargement à chaud. Valeur invalide : ignorée avec un avertissement (paramètre, ligne, valeur retenue), sans bloquer le démarrage.

## Critères d'acceptation
- [ ] Langue et requêtes par défaut modifiables dans l'UI et dans le fichier, avec effet immédiat.
- [ ] La provenance affichée est correcte sur les 6 niveaux (tests).
- [ ] `settings.schema.json` est régénéré au build ; `cargo xtask check` échoue s'il diffère de la version commitée.
- [ ] Tous les paramètres sont documentés dans les trois langues.
