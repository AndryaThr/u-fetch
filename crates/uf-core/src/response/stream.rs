//! JSONPath et tableau sur une réponse lue en flux (plans 17 et 65) : seul ce
//! qui est rendu reste en mémoire, même pour un body de plusieurs centaines de Mo.
//!
//! Les étapes simples du chemin (`.nom`, `['nom']`, `[3]`, `[*]`, `.*`) et les
//! filtres sur l'élément lui-même se suivent pendant la lecture ; le reste de
//! l'expression s'applique à chaque nœud atteint.

use std::io::{BufReader, Read};

use serde::de::{DeserializeSeed, Deserializer, Error, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    Name(String),
    Index(usize),
    /// Tous les enfants d'un tableau ou d'un objet.
    Each,
    /// Les éléments d'un tableau, et de rien d'autre ([`Walked::array`]).
    Rows,
}

/// Fin d'une lecture.
#[derive(Debug, Default, PartialEq)]
pub struct Walked {
    /// Arrêtée avant la fin, à la demande.
    pub stopped: bool,
    /// [`Step::Rows`] a trouvé un tableau, même vide.
    pub array: bool,
}

/// Expression découpée : étapes suivies en flux, puis ce qui reste à appliquer.
#[derive(Debug, PartialEq)]
pub struct Plan {
    pub steps: Vec<Step>,
    /// Expression à appliquer à chaque nœud ; `$` : le nœud lui-même.
    pub rest: String,
    /// `rest` est un filtre : le nœud lui est présenté seul dans un tableau.
    pub wrapped: bool,
}

/// Découpe une expression déjà validée par `serde_json_path`.
pub fn plan(expression: &str) -> Plan {
    let mut steps = Vec::new();
    let mut rest = expression.trim().strip_prefix('$').unwrap_or_default();
    while let Some((step, after)) = step(rest) {
        steps.push(step);
        rest = after;
    }
    // Un filtre qui remonte à la racine (`$`) a besoin de tout le document.
    let wrapped = rest.starts_with("[?") && !rest.contains('$');
    if wrapped {
        steps.push(Step::Each);
    } else if rest.contains('$') {
        return Plan {
            steps: Vec::new(),
            rest: expression.trim().to_owned(),
            wrapped: false,
        };
    }
    Plan {
        steps,
        rest: format!("${rest}"),
        wrapped,
    }
}

fn step(text: &str) -> Option<(Step, &str)> {
    if let Some(after) = text.strip_prefix("[*]").or_else(|| text.strip_prefix(".*")) {
        return Some((Step::Each, after));
    }
    if let Some(inner) = text.strip_prefix('[') {
        if let Some(quote) = inner.chars().next().filter(|c| matches!(c, '\'' | '"')) {
            let (name, after) = inner[1..].split_once(quote)?;
            let after = after.strip_prefix(']')?;
            return (!name.contains('\\')).then(|| (Step::Name(name.to_owned()), after));
        }
        let (index, after) = inner.split_once(']')?;
        let digits = !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit());
        return digits.then_some((Step::Index(index.parse().ok()?), after));
    }
    let inner = text.strip_prefix('.')?;
    let end = inner
        .find(|c: char| c.is_ascii() && !c.is_ascii_alphanumeric() && c != '_')
        .unwrap_or(inner.len());
    (end > 0).then(|| (Step::Name(inner[..end].to_owned()), &inner[end..]))
}

/// Donne à `found` chaque nœud atteint par `steps`, dans l'ordre du document,
/// jusqu'à ce qu'il réponde `false`.
pub fn walk(
    input: impl Read,
    steps: &[Step],
    found: &mut dyn FnMut(Value) -> bool,
) -> Result<Walked, serde_json::Error> {
    let mut walked = Walked::default();
    let mut reader =
        serde_json::Deserializer::from_reader(BufReader::with_capacity(1 << 16, input));
    let read = Node {
        steps,
        found,
        walked: &mut walked,
    }
    .deserialize(&mut reader)
    .and_then(|()| reader.end());
    match read {
        // L'arrêt demandé remonte comme une erreur de lecture.
        _ if walked.stopped => Ok(walked),
        read => read.map(|()| walked),
    }
}

struct Node<'a> {
    steps: &'a [Step],
    found: &'a mut dyn FnMut(Value) -> bool,
    walked: &'a mut Walked,
}

impl Node<'_> {
    fn child(&mut self) -> Node<'_> {
        Node {
            steps: &self.steps[1..],
            found: &mut *self.found,
            walked: &mut *self.walked,
        }
    }
}

impl<'de> DeserializeSeed<'de> for Node<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(self, input: D) -> Result<(), D::Error> {
        if !self.steps.is_empty() {
            return input.deserialize_any(self);
        }
        let value = <Value as serde::Deserialize>::deserialize(input)?;
        if (self.found)(value) {
            return Ok(());
        }
        self.walked.stopped = true;
        Err(D::Error::custom("arrêt demandé"))
    }
}

impl<'de> Visitor<'de> for Node<'_> {
    type Value = ();

    fn expecting(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("du JSON")
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut map: A) -> Result<(), A::Error> {
        while let Some(key) = map.next_key::<String>()? {
            let wanted = match &self.steps[0] {
                Step::Name(name) => *name == key,
                Step::Each => true,
                Step::Index(_) | Step::Rows => false,
            };
            if wanted {
                map.next_value_seed(self.child())?;
            } else {
                map.next_value::<IgnoredAny>()?;
            }
        }
        Ok(())
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut seq: A) -> Result<(), A::Error> {
        if self.steps[0] == Step::Rows {
            self.walked.array = true;
        }
        for at in 0.. {
            let wanted = match &self.steps[0] {
                Step::Index(index) => *index == at,
                Step::Each | Step::Rows => true,
                Step::Name(_) => false,
            };
            let more = if wanted {
                seq.next_element_seed(self.child())?.is_some()
            } else {
                seq.next_element::<IgnoredAny>()?.is_some()
            };
            if !more {
                break;
            }
        }
        Ok(())
    }

    // Une valeur simple n'a pas d'enfants : rien à cet endroit.
    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }
    fn visit_bool<E>(self, _: bool) -> Result<(), E> {
        Ok(())
    }
    fn visit_i64<E>(self, _: i64) -> Result<(), E> {
        Ok(())
    }
    fn visit_u64<E>(self, _: u64) -> Result<(), E> {
        Ok(())
    }
    fn visit_f64<E>(self, _: f64) -> Result<(), E> {
        Ok(())
    }
    fn visit_str<E>(self, _: &str) -> Result<(), E> {
        Ok(())
    }
}
