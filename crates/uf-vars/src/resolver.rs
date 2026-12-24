//! Portées, résolution `{{nom}}` récursive et provenance.

use std::cell::Cell;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use uf_model::CoreError;

use crate::dynamic::{self, Rng};
use crate::functions::{self, Argument, TemplateFunctions};

/// Profondeur maximale de résolution récursive d'une valeur.
pub const MAX_DEPTH: usize = 10;

/// Portée d'une variable. `Dynamic` n'est jamais fournie par un appelant :
/// elle sert uniquement à la provenance des variables `{{$random…}}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScopeKind {
    Global,
    Collection,
    Environment,
    Data,
    Local,
    Dynamic,
}

impl ScopeKind {
    /// Portées réelles, de la plus faible à la plus forte (ordre de Postman).
    pub const ALL: [ScopeKind; 5] = [
        ScopeKind::Global,
        ScopeKind::Collection,
        ScopeKind::Environment,
        ScopeKind::Data,
        ScopeKind::Local,
    ];

    pub fn code(self) -> &'static str {
        match self {
            ScopeKind::Global => "global",
            ScopeKind::Collection => "collection",
            ScopeKind::Environment => "environment",
            ScopeKind::Data => "data",
            ScopeKind::Local => "local",
            ScopeKind::Dynamic => "dynamic",
        }
    }

    fn rank(self) -> u8 {
        match self {
            ScopeKind::Global => 0,
            ScopeKind::Collection => 1,
            ScopeKind::Environment => 2,
            ScopeKind::Data => 3,
            ScopeKind::Local => 4,
            ScopeKind::Dynamic => 5,
        }
    }
}

/// Valeur d'une variable ; `secret` la fait masquer et la sort des fichiers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Value {
    pub text: String,
    pub secret: bool,
}

impl Value {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            secret: false,
        }
    }

    pub fn secret(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            secret: true,
        }
    }
}

impl From<&str> for Value {
    fn from(text: &str) -> Self {
        Value::new(text)
    }
}

impl From<String> for Value {
    fn from(text: String) -> Self {
        Value::new(text)
    }
}

/// Une portée nommée et ses variables. Dans une même portée, la dernière
/// déclaration d'un nom gagne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub kind: ScopeKind,
    pub name: String,
    pub vars: Vec<(String, Value)>,
    /// Valeurs venues de l'extérieur (réponse d'un serveur, fichier de données) :
    /// injectées telles quelles. Un `{{secret}}` qu'elles contiennent n'est pas
    /// développé, sinon un serveur pourrait se faire envoyer nos variables.
    pub literal: bool,
}

impl Scope {
    pub fn new(kind: ScopeKind, name: impl Into<String>) -> Self {
        Self {
            kind,
            name: name.into(),
            vars: Vec::new(),
            literal: false,
        }
    }

    /// Portée dont les valeurs ne sont jamais développées.
    pub fn literal(kind: ScopeKind, name: impl Into<String>) -> Self {
        Self {
            literal: true,
            ..Self::new(kind, name)
        }
    }

    pub fn with(mut self, name: impl Into<String>, value: impl Into<Value>) -> Self {
        self.vars.push((name.into(), value.into()));
        self
    }

    pub fn with_secret(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.vars.push((name.into(), Value::secret(value)));
        self
    }

    pub fn get(&self, name: &str) -> Option<&Value> {
        self.vars
            .iter()
            .rev()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value)
    }
}

/// Variable résolue : valeur (déjà développée par `render`), portée et nom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resolved {
    pub value: String,
    pub scope: ScopeKind,
    pub scope_name: String,
    pub secret: bool,
}

/// Position en octets d'un jeton `{{nom}}` dans le texte d'origine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    pub start: usize,
    pub end: usize,
}

/// Référence de variable rencontrée dans un gabarit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VarRef {
    pub name: String,
    pub span: Span,
    pub resolved: Option<Resolved>,
}

/// Texte rendu et références de ses variables (au premier niveau).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rendered {
    pub text: String,
    pub refs: Vec<VarRef>,
}

struct Token {
    start: usize,
    end: usize,
    name: String,
}

/// Jetons `{{nom}}` d'un gabarit ; un jeton vide ou imbriqué est ignoré.
fn tokens(template: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(rel) = template[from..].find("{{") {
        let start = from + rel;
        let Some(close) = template[start + 2..].find("}}") else {
            break;
        };
        let inner_end = start + 2 + close;
        let name = template[start + 2..inner_end].trim();
        let end = inner_end + 2;
        if name.is_empty() || name.contains("{{") {
            from = start + 2;
            continue;
        }
        out.push(Token {
            start,
            end,
            name: name.to_owned(),
        });
        from = end;
    }
    out
}

/// Noms des jetons `{{nom}}` d'un texte, dans l'ordre d'apparition.
pub fn token_names(template: &str) -> Vec<String> {
    tokens(template)
        .into_iter()
        .map(|token| token.name)
        .collect()
}

/// Résolveur ordonné de portées. `new` trie les portées par priorité (tri
/// stable : pour une même portée, la dernière de la liste gagne) ; la surcharge
/// CI (`UFETCH_VAR_*`) se place au-dessus via `ScopeKind::Local`.
#[derive(Debug, Clone)]
pub struct Resolver {
    scopes: Vec<Scope>,
    rng: Cell<u64>,
    functions: Option<Arc<dyn TemplateFunctions>>,
}

impl Resolver {
    pub fn new(mut scopes: Vec<Scope>) -> Self {
        scopes.sort_by_key(|scope| scope.kind.rank());
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15)
            ^ 0xA076_1D64_78BD_642F;
        Self {
            scopes,
            rng: Cell::new(seed),
            functions: None,
        }
    }

    /// Générateur à graine fixe (tests reproductibles).
    pub fn with_seed(mut scopes: Vec<Scope>, seed: u64) -> Self {
        scopes.sort_by_key(|scope| scope.kind.rank());
        Self {
            scopes,
            rng: Cell::new(seed),
            functions: None,
        }
    }

    /// Fonctions appelées par `{{fn:<nom> …}}`.
    pub fn with_functions(mut self, functions: Option<Arc<dyn TemplateFunctions>>) -> Self {
        self.functions = functions;
        self
    }

    /// D'autres portées, avec les mêmes fonctions.
    pub fn with_scopes(&self, scopes: Vec<Scope>) -> Self {
        Self::new(scopes).with_functions(self.functions.clone())
    }

    /// Évalue un jeton `fn:…` : son résultat, et si un secret y est entré. `None`
    /// si ce n'est pas un appel, ou si la fonction ou une variable est inconnue.
    fn call(
        &self,
        token: &str,
        depth: usize,
        rng: &mut Rng,
    ) -> Result<Option<(String, bool)>, CoreError> {
        let (Some(functions), Some(call)) = (&self.functions, functions::parse(token)) else {
            return Ok(None);
        };
        let call = call?;
        let mut args = Vec::with_capacity(call.args.len());
        let mut secret = false;
        for arg in call.args {
            let name = match arg {
                Argument::Text(text) => {
                    args.push(text);
                    continue;
                }
                Argument::Variable(name) => name,
            };
            match self.lookup(&name) {
                None => return Ok(None),
                Some((resolved, true)) => {
                    secret |= resolved.secret;
                    args.push(resolved.value);
                }
                Some((resolved, false)) => {
                    let (value, nested) = self.expand(&resolved.value, depth + 1, rng, &name)?;
                    secret |= resolved.secret || nested;
                    args.push(value);
                }
            }
        }
        let value = functions.evaluate(call.name, &args).transpose()?;
        Ok(value.map(|value| (value, secret)))
    }

    pub fn scopes(&self) -> &[Scope] {
        &self.scopes
    }

    /// Variable statique de plus haute priorité (valeur non développée).
    pub fn resolve(&self, name: &str) -> Option<Resolved> {
        self.lookup(name).map(|(resolved, _)| resolved)
    }

    /// Comme [`Self::resolve`], avec le caractère littéral de la valeur.
    fn lookup(&self, name: &str) -> Option<(Resolved, bool)> {
        self.scopes.iter().rev().find_map(|scope| {
            let value = scope.get(name)?;
            let resolved = Resolved {
                value: value.text.clone(),
                scope: scope.kind,
                scope_name: scope.name.clone(),
                secret: value.secret,
            };
            Some((resolved, scope.literal))
        })
    }

    /// Remplace les jetons `{{nom}}` ; un nom inconnu reste tel quel et figure
    /// dans `refs` avec `resolved: None`. Les références recensées sont celles du
    /// gabarit de premier niveau, avec leur position dans ce gabarit.
    pub fn render(&self, template: &str) -> Result<Rendered, CoreError> {
        let mut rng = Rng::new(self.rng.get());
        let rendered = self.render_inner(template, &mut rng);
        self.rng.set(rng.state());
        rendered
    }

    fn render_inner(&self, template: &str, rng: &mut Rng) -> Result<Rendered, CoreError> {
        let mut text = String::with_capacity(template.len());
        let mut refs = Vec::new();
        let mut cursor = 0;
        for token in tokens(template) {
            text.push_str(&template[cursor..token.start]);
            cursor = token.end;
            if let Some(value) = dynamic::generate(&token.name, rng) {
                text.push_str(&value);
                refs.push(VarRef {
                    name: token.name,
                    span: Span {
                        start: token.start,
                        end: token.end,
                    },
                    resolved: Some(Resolved {
                        value,
                        scope: ScopeKind::Dynamic,
                        scope_name: "dynamic".to_owned(),
                        secret: false,
                    }),
                });
                continue;
            }
            let span = Span {
                start: token.start,
                end: token.end,
            };
            if let Some((value, secret)) = self.call(&token.name, 0, rng)? {
                text.push_str(&value);
                refs.push(VarRef {
                    name: token.name,
                    span,
                    resolved: Some(Resolved {
                        value,
                        scope: ScopeKind::Dynamic,
                        scope_name: "plugin".to_owned(),
                        secret,
                    }),
                });
                continue;
            }
            match self.lookup(&token.name) {
                None => {
                    text.push_str(&template[token.start..token.end]);
                    refs.push(VarRef {
                        name: token.name,
                        span,
                        resolved: None,
                    });
                }
                Some((resolved, literal)) => {
                    let (value, nested_secret) = if literal {
                        (resolved.value, false)
                    } else {
                        self.expand(&resolved.value, 1, rng, &token.name)?
                    };
                    text.push_str(&value);
                    refs.push(VarRef {
                        name: token.name,
                        span,
                        resolved: Some(Resolved {
                            value,
                            scope: resolved.scope,
                            scope_name: resolved.scope_name,
                            secret: resolved.secret || nested_secret,
                        }),
                    });
                }
            }
        }
        text.push_str(&template[cursor..]);
        Ok(Rendered { text, refs })
    }

    /// Développe récursivement la valeur d'une variable ; renvoie aussi si un
    /// secret a été utilisé dans la chaîne.
    fn expand(
        &self,
        template: &str,
        depth: usize,
        rng: &mut Rng,
        root: &str,
    ) -> Result<(String, bool), CoreError> {
        let found = tokens(template);
        if found.is_empty() {
            return Ok((template.to_owned(), false));
        }
        if depth > MAX_DEPTH {
            return Err(CoreError::new("vars-cycle").arg("name", root));
        }
        let mut text = String::with_capacity(template.len());
        let mut secret = false;
        let mut cursor = 0;
        for token in found {
            text.push_str(&template[cursor..token.start]);
            cursor = token.end;
            if let Some(value) = dynamic::generate(&token.name, rng) {
                text.push_str(&value);
                continue;
            }
            if let Some((value, nested)) = self.call(&token.name, depth, rng)? {
                secret |= nested;
                text.push_str(&value);
                continue;
            }
            match self.lookup(&token.name) {
                None => text.push_str(&template[token.start..token.end]),
                Some((resolved, true)) => {
                    secret |= resolved.secret;
                    text.push_str(&resolved.value);
                }
                Some((resolved, false)) => {
                    let (value, nested) = self.expand(&resolved.value, depth + 1, rng, root)?;
                    secret |= resolved.secret || nested;
                    text.push_str(&value);
                }
            }
        }
        text.push_str(&template[cursor..]);
        Ok((text, secret))
    }
}

/// Préfixe des surcharges CI : `UFETCH_VAR_<nom>` (casse du suffixe conservée).
pub const CI_PREFIX: &str = "UFETCH_VAR_";

/// Portée la plus forte issue des variables d'environnement `UFETCH_VAR_*`.
/// À joindre au résolveur après les portées de collection (elle est `Local`).
pub fn ci_scope<I>(entries: I) -> Option<Scope>
where
    I: IntoIterator<Item = (String, String)>,
{
    let mut scope = Scope::new(ScopeKind::Local, "ci");
    for (key, value) in entries {
        if let Some(name) = key.strip_prefix(CI_PREFIX)
            && !name.is_empty()
        {
            scope.vars.push((name.to_owned(), Value::new(value)));
        }
    }
    (!scope.vars.is_empty()).then_some(scope)
}

/// Surcharges `--env-var nom=valeur` et `--global-var` (plan 34) : dernière portée
/// de `kind`, comme avec Newman. Un script peut donc les modifier.
pub fn cli_scope<I, S>(kind: ScopeKind, pairs: I) -> Result<Option<Scope>, CoreError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<str>,
{
    let mut scope = Scope::new(kind, "cli");
    for pair in pairs {
        let pair = pair.as_ref();
        let Some((name, value)) = pair.split_once('=') else {
            return Err(CoreError::new("vars-override-invalid").arg("value", pair));
        };
        let name = name.trim();
        if name.is_empty() {
            return Err(CoreError::new("vars-override-invalid").arg("value", pair));
        }
        scope.vars.push((name.to_owned(), Value::new(value)));
    }
    Ok((!scope.vars.is_empty()).then_some(scope))
}
