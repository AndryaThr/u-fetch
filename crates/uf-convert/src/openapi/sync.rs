//! Synchronisation spec → collection (plan 53) : fusion à trois voies, par
//! opération, entre la requête d'ici, celle de la dernière spec synchronisée et
//! celle de la spec d'aujourd'hui. Les scripts, réglages, attentes et exemples n'y
//! prennent pas part : ils restent tels quels.

use uf_model::collection::{Example, Request};
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, ToNode};
use uf_store::semantic::{self, Change, ChangeKind};

use super::FORMAT;
use crate::ir::{ImportItem, get_ext, put_ext};

/// Clés d'une requête que la spécification décrit.
const SYNCED: &[&str] = &[
    "name",
    "method",
    "url",
    "pathParams",
    "params",
    "headers",
    "body",
    "auth",
    "docs",
];

/// Opération de la spec, lue par l'importeur.
#[derive(Debug, Clone, PartialEq)]
pub struct Operation {
    pub tag: Option<String>,
    pub request: Request,
    pub examples: Vec<Example>,
}

/// Requête de la collection et son fichier.
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub path: String,
    pub request: Request,
}

/// Changement proposé pour une opération.
#[derive(Debug, Clone, PartialEq)]
pub struct SyncChange {
    /// `operationId`, sinon `GET /users/{}`.
    pub key: String,
    pub kind: ChangeKind,
    pub name: String,
    pub method: String,
    /// Chemin de l'opération : `/users/:id`.
    pub route: String,
    /// Fichier de la requête d'ici.
    pub path: Option<String>,
    pub fields: Vec<Change>,
    /// Changements de la spec laissés de côté : le même champ a changé ici.
    pub kept: Vec<Change>,
    /// Faux : déjà refusé, ou requête supprimée ici.
    pub suggested: bool,
    /// Ce qu'il faut écrire (ajout ou modification).
    pub result: Option<Operation>,
}

/// `operationId` gardé par l'import.
pub fn operation_id(request: &Request) -> Option<String> {
    get_ext(&request.extra, FORMAT)?
        .get("operationId")?
        .as_str()
        .map(str::to_owned)
}

/// Sépare le préfixe d'une URL (`{{baseUrl}}`, `https://hôte`) de son chemin.
pub fn split_url(url: &str) -> (&str, &str) {
    let start = if url.starts_with("{{") {
        url.find("}}").map_or(0, |end| end + 2)
    } else {
        url.find("://").map_or(0, |at| {
            url[at + 3..].find('/').map_or(url.len(), |s| at + 3 + s)
        })
    };
    let (prefix, rest) = url.split_at(start);
    let end = rest.find(['?', '#']).unwrap_or(rest.len());
    (prefix, &rest[..end])
}

/// Chemin sans le nom de ses paramètres : `/users/{}`.
pub fn shape_of(path: &str) -> String {
    let segments = path.trim_end_matches('/').split('/').map(|segment| {
        let variable = segment.starts_with(':') || segment.contains('{');
        if variable { "{}" } else { segment }
    });
    segments.collect::<Vec<_>>().join("/")
}

fn route(request: &Request) -> String {
    let method = request.method.to_uppercase();
    format!("{method} {}", shape_of(split_url(&request.url).1))
}

pub fn key(request: &Request) -> String {
    operation_id(request).unwrap_or_else(|| route(request))
}

/// Apparie `wanted` à `known` : par `operationId`, puis par méthode et chemin parmi
/// ceux qui restent.
pub(super) fn pair<'k>(
    wanted: &[&Request],
    known: &[&'k Request],
) -> Vec<Option<(usize, &'k Request)>> {
    let mut taken = vec![false; known.len()];
    let mut out = vec![None; wanted.len()];
    for by_id in [true, false] {
        for (at, request) in wanted.iter().enumerate() {
            if out[at].is_some() {
                continue;
            }
            let id = operation_id(request);
            if by_id && id.is_none() {
                continue;
            }
            let found = known.iter().enumerate().position(|(index, other)| {
                !taken[index]
                    && if by_id {
                        operation_id(other) == id
                    } else {
                        route(other) == route(request)
                    }
            });
            if let Some(index) = found {
                taken[index] = true;
                out[at] = Some((index, known[index]));
            }
        }
    }
    out
}

/// Opérations d'un import, à plat, avec leur tag.
pub fn operations(items: &[ImportItem]) -> Vec<Operation> {
    let mut out = Vec::new();
    for item in items {
        match item {
            ImportItem::Folder { children, .. } => {
                for mut operation in operations(children) {
                    operation.tag = Some(item.name().to_owned());
                    out.push(operation);
                }
            }
            ImportItem::Request { request, examples } => out.push(Operation {
                tag: None,
                request: request.clone(),
                examples: examples.clone(),
            }),
            _ => {}
        }
    }
    out
}

/// `local` dont les champs synchronisés sont ceux de `source`, à l'adresse près.
fn dressed(local: &Request, source: &Request) -> Request {
    let mut out = local.clone();
    let source = source.clone();
    let (prefix, own) = split_url(&local.url);
    let (_, path) = split_url(&source.url);
    out.url = if shape_of(own) == shape_of(path) && local.method == source.method {
        local.url.clone()
    } else {
        format!("{prefix}{path}")
    };
    out.name = source.name;
    out.method = source.method;
    out.path_params = source.path_params;
    out.params = source.params;
    out.headers = source.headers;
    out.body = source.body;
    out.auth = source.auth;
    out.docs = source.docs;
    if let Some(ext) = get_ext(&source.extra, FORMAT) {
        put_ext(&mut out.extra, FORMAT, ext);
    }
    out
}

fn synced(request: &Request) -> Node {
    let Node::Map(map) = request.to_node() else {
        return Node::Map(Map::new());
    };
    Node::Map(Map(map
        .0
        .into_iter()
        .filter(|(key, _)| SYNCED.contains(&key.as_str()))
        .collect()))
}

/// Les deux requêtes décrivent-elles la même opération, champ pour champ ?
pub fn same(left: &Request, right: &Request) -> bool {
    synced(left) == synced(&dressed(left, right))
}

/// Fusionne une opération ; `base` absente : la spec complète la requête d'ici.
fn merge(local: &Request, base: Option<&Request>, spec: &Request) -> (Request, Vec<Change>) {
    let ours = local.to_node();
    let base = base.map(|base| dressed(local, base).to_node());
    let theirs = dressed(local, spec).to_node();
    let blind = base.is_none();
    let mut kept = Vec::new();
    let resolve = &mut |conflict: &semantic::Conflict| {
        let place = &conflict.place;
        // Sans base, l'adresse vient de la spec et les valeurs d'ici restent.
        if blind && ["method", "url"].contains(&place.field.as_str()) {
            return conflict.theirs.clone();
        }
        let shown = |node: &Option<Node>| node.as_ref().map(semantic::shown);
        if !blind {
            kept.push(Change {
                path: place.path.clone(),
                field: place.field.clone(),
                name: place.name.clone(),
                rest: place.rest.clone(),
                kind: ChangeKind::Modified,
                before: shown(&conflict.ours),
                after: shown(&conflict.theirs),
                patch: None,
                additions: 0,
                deletions: 0,
            });
        }
        conflict.ours.clone()
    };
    let (node, _) = semantic::merge_nodes(base.as_ref(), &ours, &theirs, resolve);
    // Une fusion illisible n'écrit rien : la requête d'ici reste.
    let merged = Request::from_node(node, "").unwrap_or_else(|_| local.clone());
    (merged, kept)
}

/// Écarts entre la collection et sa spec. `base` : requêtes de la dernière spec
/// synchronisée, opération par opération.
pub fn sync(spec: &[Operation], locals: &[Local], base: &[Request]) -> Vec<SyncChange> {
    let wanted: Vec<&Request> = spec.iter().map(|op| &op.request).collect();
    let here: Vec<&Request> = locals.iter().map(|local| &local.request).collect();
    let before: Vec<&Request> = base.iter().collect();
    let local_of = pair(&wanted, &here);
    let base_of = pair(&wanted, &before);
    let mut out = Vec::new();
    for (at, operation) in spec.iter().enumerate() {
        let request = &operation.request;
        let known = base_of[at].map(|(_, base)| base);
        let change = |kind, path, fields, kept, suggested, result| SyncChange {
            key: key(request),
            kind,
            name: request.name.clone(),
            method: request.method.clone(),
            route: split_url(&request.url).1.to_owned(),
            path,
            fields,
            kept,
            suggested,
            result: Some(result),
        };
        let Some((index, local)) = local_of[at] else {
            // Connue de la base et absente d'ici : supprimée exprès.
            out.push(change(
                ChangeKind::Added,
                None,
                Vec::new(),
                Vec::new(),
                known.is_none(),
                operation.clone(),
            ));
            continue;
        };
        let (merged, kept) = merge(local, known, request);
        let fields = semantic::diff(&synced(local), &synced(&merged));
        if fields.is_empty() && kept.is_empty() {
            continue;
        }
        out.push(change(
            ChangeKind::Modified,
            Some(locals[index].path.clone()),
            fields,
            kept,
            true,
            Operation {
                request: merged,
                ..operation.clone()
            },
        ));
    }
    // Disparues de la spec : seulement ce qui en venait.
    let matched: Vec<usize> = local_of.iter().flatten().map(|(index, _)| *index).collect();
    let rest: Vec<usize> = (0..locals.len()).filter(|i| !matched.contains(i)).collect();
    let orphans: Vec<&Request> = rest.iter().map(|i| here[*i]).collect();
    let was: Vec<_> = pair(&orphans, &before);
    for (at, index) in rest.into_iter().enumerate() {
        let request = &locals[index].request;
        if was[at].is_none() && operation_id(request).is_none() {
            continue;
        }
        out.push(SyncChange {
            key: key(request),
            kind: ChangeKind::Removed,
            name: request.name.clone(),
            method: request.method.clone(),
            route: split_url(&request.url).1.to_owned(),
            path: Some(locals[index].path.clone()),
            fields: Vec::new(),
            kept: Vec::new(),
            suggested: true,
            result: None,
        });
    }
    out
}

/// Base après synchronisation : la spec d'aujourd'hui, sauf pour les changements
/// refusés (`declined`), qui gardent leur ancienne version et seront reproposés.
pub fn next_base(
    spec: &[Operation],
    base: &[Request],
    declined: &dyn Fn(&str) -> bool,
) -> Vec<Request> {
    let wanted: Vec<&Request> = spec.iter().map(|op| &op.request).collect();
    let before: Vec<&Request> = base.iter().collect();
    let known = pair(&wanted, &before);
    let mut out: Vec<Request> = Vec::new();
    for (at, request) in wanted.iter().enumerate() {
        if !declined(&key(request)) {
            out.push((*request).clone());
        } else if let Some((_, old)) = known[at] {
            out.push(old.clone());
        }
    }
    let used: Vec<usize> = known.iter().flatten().map(|(index, _)| *index).collect();
    let gone = base.iter().enumerate().filter(|(i, _)| !used.contains(i));
    out.extend(
        gone.filter(|(_, old)| declined(&key(old)))
            .map(|(_, old)| old.clone()),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::Input;
    use uf_model::collection::Scripts;

    const SPEC: &str = r#"{
      "openapi": "3.1.0", "info": { "title": "S", "version": "1" },
      "servers": [ { "url": "https://x.test" } ],
      "paths": {
        "/users/{id}": { "get": { "operationId": "getUser", "summary": "User",
          "parameters": [ { "name": "id", "in": "path", "required": true, "schema": { "type": "integer", "example": 1 } },
                          { "name": "lang", "in": "query", "schema": { "type": "string", "example": "fr" } } ],
          "responses": {} } },
        "/users": { "post": { "summary": "Create", "responses": {},
          "requestBody": { "content": { "application/json": { "example": { "name": "Ada", "age": 3 } } } } } },
        "/old": { "get": { "operationId": "old", "responses": {} } }
      } }"#;

    fn read(text: &str) -> Vec<Operation> {
        let mut n = 0;
        let mut ids = || {
            n += 1;
            format!("id{n}")
        };
        let import = super::super::import(&Input::new("s.json", text), &mut ids).unwrap();
        operations(&import.items)
    }

    /// La collection telle que l'import l'a écrite, et sa base.
    fn start() -> (Vec<Local>, Vec<Request>) {
        let base: Vec<Request> = read(SPEC).into_iter().map(|op| op.request).collect();
        let locals = base
            .iter()
            .enumerate()
            .map(|(i, request)| Local {
                path: format!("collection/r{i}.req.yaml"),
                request: request.clone(),
            })
            .collect();
        (locals, base)
    }

    fn local<'a>(locals: &'a mut [Local], name: &str) -> &'a mut Request {
        let found = locals.iter_mut().find(|l| l.request.name == name);
        &mut found.unwrap().request
    }

    #[test]
    fn an_unchanged_spec_proposes_nothing() {
        let (mut locals, base) = start();
        local(&mut locals, "User").params[0].value = Some("mg".into());
        assert_eq!(sync(&read(SPEC), &locals, &base), []);
    }

    #[test]
    fn only_the_spec_changes_reach_the_request() {
        let (mut locals, base) = start();
        let user = local(&mut locals, "User");
        user.scripts = Some(Scripts {
            pre_request: None,
            post_response: Some("pm.test('ok', () => {});".into()),
            dialect: None,
            extra: Map::new(),
        });
        user.docs = Some("Notes d'ici".into());
        user.params[0].value = Some("mg".into());
        user.url = "{{api}}/users/:id".into();
        let user = user.clone();
        let spec = SPEC
            .replace(
                r#"{ "name": "lang""#,
                r#"{ "name": "page", "in": "query", "required": true, "schema": { "type": "integer", "example": 2 } }, { "name": "lang""#,
            )
            .replace(r#""summary": "User""#, r#""summary": "One user", "description": "Doc de la spec""#)
            .replace(r#""age": 3"#, r#""age": 3, "mail": "a@b.c""#)
            .replace("/old", "/new")
            .replace(r#""operationId": "old""#, r#""operationId": "fresh""#);
        let changes = sync(&read(&spec), &locals, &base);
        let of = |key: &str| changes.iter().find(|c| c.key == key).unwrap();
        let change = of("getUser");
        assert_eq!(change.kind, ChangeKind::Modified);
        let merged = &change.result.as_ref().unwrap().request;
        assert_eq!(merged.scripts, user.scripts);
        assert_eq!(merged.docs, user.docs);
        assert_eq!(merged.url, user.url);
        assert_eq!(merged.id, user.id);
        assert_eq!(merged.name, "One user");
        let params: Vec<_> = merged
            .params
            .iter()
            .map(|p| (&*p.name, p.value.as_deref()))
            .collect();
        assert!(params.contains(&("lang", Some("mg"))) && params.contains(&("page", Some("2"))));
        let fields: Vec<&str> = change.fields.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(fields, ["name", "params[page]"]);
        // La doc a changé des deux côtés : celle d'ici reste, et c'est dit.
        assert_eq!(change.kept[0].path, "docs");
        assert!(of("POST /users").fields[0].path.starts_with("body"));
        assert_eq!(of("fresh").kind, ChangeKind::Added);
        assert_eq!(of("old").kind, ChangeKind::Removed);
        assert_eq!(changes.len(), 4);
    }

    #[test]
    fn a_moved_operation_is_followed_by_its_id() {
        let (locals, base) = start();
        let spec = SPEC.replace("/users/{id}", "/v2/people/{id}");
        let changes = sync(&read(&spec), &locals, &base);
        assert_eq!(changes.len(), 1);
        let merged = &changes[0].result.as_ref().unwrap().request;
        assert_eq!(merged.url, "{{baseUrl}}/v2/people/:id");
        assert_eq!(changes[0].path.as_deref(), Some("collection/r0.req.yaml"));
    }

    #[test]
    fn own_requests_and_deleted_ones_are_respected() {
        let (mut locals, base) = start();
        locals.retain(|l| l.request.name != "Create");
        let mut own = locals[0].clone();
        own.path = "collection/own.req.yaml".into();
        own.request.url = "{{baseUrl}}/own".into();
        own.request.extra = Map::new();
        locals.push(own);
        let changes = sync(&read(SPEC), &locals, &base);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].kind, ChangeKind::Added);
        assert!(!changes[0].suggested);
    }

    #[test]
    fn a_declined_change_comes_back() {
        let (locals, base) = start();
        let spec = read(&SPEC.replace(r#""summary": "User""#, r#""summary": "One user""#));
        let kept = next_base(&spec, &base, &|key| key == "getUser");
        assert_eq!(sync(&spec, &locals, &kept).len(), 1);
        let done = next_base(&spec, &base, &|_| false);
        assert_eq!(done.len(), 3);
        // Sans la clé, la base suit la spec : garder le nom d'ici est un choix d'ici.
        assert_eq!(sync(&spec, &locals, &done), []);
    }

    #[test]
    fn without_a_base_local_values_stay() {
        let (mut locals, _) = start();
        let user = local(&mut locals, "User");
        user.params[0].value = Some("mg".into());
        user.docs = Some("ici".into());
        user.headers.push(crate::ir::kv("X-Own", "1"));
        assert_eq!(sync(&read(SPEC), &locals, &[]), []);
        let spec = SPEC.replace("/users/{id}", "/people/{id}");
        let changes = sync(&read(&spec), &locals, &[]);
        assert_eq!(changes.len(), 1);
        let merged = &changes[0].result.as_ref().unwrap().request;
        assert_eq!(merged.url, "{{baseUrl}}/people/:id");
        assert_eq!(merged.headers.len(), 1);
    }
}
