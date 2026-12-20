//! Arbre de document ordonné, indépendant de la syntaxe (YAML sur disque).
//!
//! Les scalaires ne sont **pas typés** à la lecture : c'est le schéma qui décide
//! (`no` reste la chaîne `no` si le champ est une chaîne). Les clés gardent leur
//! ordre, ce qui permet de conserver les clés inconnues à la réécriture.

/// Valeur scalaire telle qu'écrite dans le fichier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scalar {
    pub text: String,
    /// `true` : scalaire nu (`plain`), réémis tel quel (booléens, nombres, clés inconnues).
    /// `false` : chaîne, réémise selon les règles canoniques (nue, entre guillemets ou en bloc).
    pub plain: bool,
}

/// Nœud du document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Node {
    Scalar(Scalar),
    Seq(Vec<Node>),
    Map(Map),
}

impl Node {
    /// Chaîne, émise selon les règles canoniques.
    pub fn string(text: impl Into<String>) -> Self {
        Node::Scalar(Scalar {
            text: text.into(),
            plain: false,
        })
    }

    /// Scalaire nu, émis tel quel (booléen, nombre).
    pub fn plain(text: impl Into<String>) -> Self {
        Node::Scalar(Scalar {
            text: text.into(),
            plain: true,
        })
    }

    pub fn kind(&self) -> &'static str {
        match self {
            Node::Scalar(_) => "scalar",
            Node::Seq(_) => "sequence",
            Node::Map(_) => "mapping",
        }
    }
}

/// Table ordonnée ; l'unicité des clés est garantie par le parseur.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Map(pub Vec<(String, Node)>);

impl Map {
    pub fn new() -> Self {
        Self(Vec::new())
    }

    pub fn get(&self, key: &str) -> Option<&Node> {
        self.0.iter().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    /// Retire la clé et renvoie sa valeur.
    pub fn take(&mut self, key: &str) -> Option<Node> {
        let i = self.0.iter().position(|(k, _)| k == key)?;
        Some(self.0.remove(i).1)
    }

    pub fn push(&mut self, key: impl Into<String>, value: Node) {
        self.0.push((key.into(), value));
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }
}
