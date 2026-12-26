//! Note d'équipe (plan 79) : `notes/<ulid>.note.yaml`. Une note, ou une réponse, par
//! fichier : deux personnes qui écrivent en même temps n'ont pas de conflit git.

use crate::record;

record! {
    /// Note d'équipe, ou réponse à une note. L'auteur et la date viennent de git.
    pub struct Note {
        req format: u32 = "format",
        req id: String = "id",
        /// Identifiant de l'élément visé ; absent : toute la collection.
        opt item: Option<String> = "item",
        /// Champ visé de l'élément : `url`, `body`, `headers[Accept]`…
        opt field: Option<String> = "field",
        /// Identifiant de la note à laquelle celle-ci répond.
        opt reply_to: Option<String> = "replyTo",
        #[schemars(extend("default" = false))]
        def(false) resolved: bool = "resolved",
        /// Texte en markdown.
        req text: String = "text",
    }
}
