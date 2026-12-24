//! Automatisations exportées vers Postman et Bruno (plan 35) : un dossier de
//! requêtes dans l'ordre, dont les scripts passent les sorties d'une étape à
//! l'autre et suivent la pagination. Les scripts sont écrits pour `pm` ;
//! l'export Bruno les convertit. Ce qu'un script ne peut pas faire (fichiers,
//! attentes, boucles, nouvelle connexion) est dit au rapport.

use std::collections::BTreeSet;

use serde_json::Value;
use uf_convert::ir::{Import, ImportItem, Note, folder};
use uf_convert::scripts::{Dialect, convert_scripts};
use uf_convert::{Format, Report};
use uf_model::CoreError;
use uf_model::automation::{
    Automation, Delay, ExtractFrom, Extractor, OnError, Paginate, PaginateKind, SaveTo, Step,
};
use uf_model::collection::{AuthConfig, KeyValue, Scripts};
use uf_model::expect::Expect;
use uf_model::node::{Map, Node};
use uf_model::record::ToNode;
use uf_runner::automation::references;
use uf_runner::expr::{Expr, Function, Op, Reference};
use uf_store::file::{Item, Kind};

use crate::automation::step_request;
use crate::collections::new_id;
use crate::import::with_dialect;
use crate::tree::Tree;

/// Ajoute à `import` un dossier par automatisation de la collection.
pub fn append(tree: &Tree, format: Format, import: &mut Import) -> Result<(), CoreError> {
    let mut paths = tree.storage().list("automations").unwrap_or_default();
    paths.sort();
    for path in paths
        .iter()
        .filter(|path| Kind::of(path) == Some(Kind::Automation))
    {
        let automation = tree.read_automation(path)?;
        if !matches!(format, Format::Postman | Format::Opencollection) {
            import
                .report
                .ignored
                .push(Note::new(&automation.name, "lost-automation"));
            continue;
        }
        let item = Writer {
            tree,
            automation: &automation,
            used: used(&automation),
            report: &mut import.report,
        }
        .folder();
        import.items.push(item);
    }
    Ok(())
}

/// Nom de variable d'une référence : `steps.login.token` → `steps_login_token`.
fn variable(segments: &[String]) -> String {
    segments
        .join("_")
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
        .collect()
}

fn js(text: &str) -> String {
    Value::from(text).to_string()
}

/// Références lues par l'automatisation hors de l'étape qui les produit.
fn used(automation: &Automation) -> BTreeSet<Vec<String>> {
    fn texts(node: &Node, out: &mut Vec<String>) {
        match node {
            Node::Scalar(scalar) => out.push(scalar.text.clone()),
            Node::Seq(items) => items.iter().for_each(|n| texts(n, out)),
            Node::Map(map) => map.0.iter().for_each(|(_, n)| texts(n, out)),
        }
    }
    let mut all = Vec::new();
    texts(&automation.to_node(), &mut all);
    all.iter()
        .filter_map(|text| Expr::parse(text).ok())
        .flat_map(|expr| {
            expr.references()
                .into_iter()
                .map(|r| r.segments.clone())
                .collect::<Vec<_>>()
        })
        .chain(
            all.iter()
                .flat_map(|text| references(text))
                .filter_map(|token| Expr::parse(&token).ok())
                .filter_map(|expr| match expr {
                    Expr::Reference(reference) => Some(reference.segments),
                    _ => None,
                }),
        )
        .collect()
}

/// JSONPath simple (`$.a[0]['b'].c[*]`) → JavaScript sur `root`.
fn path_js(path: &str, root: &str) -> Option<String> {
    let mut rest = path.trim().strip_prefix('$')?;
    let mut out = root.to_owned();
    let mut list = false;
    while !rest.is_empty() {
        let key;
        if let Some(after) = rest.strip_prefix('[') {
            let end = after.find(']')?;
            let inner = after[..end].trim();
            rest = &after[end + 1..];
            key = if inner == "*" {
                None
            } else if inner.bytes().all(|b| b.is_ascii_digit()) && !inner.is_empty() {
                Some(inner.to_owned())
            } else {
                let name = inner
                    .strip_prefix('\'')
                    .and_then(|n| n.strip_suffix('\''))
                    .or_else(|| inner.strip_prefix('"').and_then(|n| n.strip_suffix('"')))?;
                if name.contains(['\\', '\'', '"']) {
                    return None;
                }
                Some(js(name))
            };
        } else {
            let after = rest.strip_prefix('.')?;
            let end = after.find(['.', '[']).unwrap_or(after.len());
            let name = &after[..end];
            rest = &after[end..];
            if name.is_empty() {
                return None;
            }
            key = (name != "*").then(|| js(name));
        }
        match (key, list) {
            (Some(key), false) => out = format!("{out}?.[{key}]"),
            (Some(key), true) => {
                out = format!("{out}.map((v) => v?.[{key}]).filter((v) => v !== undefined)");
            }
            (None, false) => {
                out = format!("Object.values({out} ?? {{}})");
                list = true;
            }
            (None, true) => out = format!("{out}.flatMap((v) => Object.values(v ?? {{}}))"),
        }
    }
    Some(out)
}

const TEXT: &str = "const text = (v) => (v === undefined || v === null ? \"\" : typeof v === \"string\" ? v : JSON.stringify(v));";
const PARSE: &str =
    "const parse = (v) => { try { return JSON.parse(v); } catch (e) { return v; } };";
const EMPTY: &str = "const empty = (v) => v === undefined || v === null || v === \"\" || (typeof v === \"object\" && Object.keys(v).length === 0);";
const TRUTHY: &str = "const truthy = (v) => (typeof v === \"object\" ? !empty(v) : Boolean(v));";
const LEN: &str = "const len = (v) => (empty(v) ? 0 : typeof v === \"object\" ? Object.keys(v).length : typeof v === \"string\" ? v.length : 1);";
const CONTAINS: &str = "const contains = (all, one) => (typeof all === \"string\" ? all.includes(text(one)) : Array.isArray(all) ? all.some((v) => v == one) : typeof all === \"object\" && all !== null && text(one) in all);";

/// Code d'un script et fonctions dont il a besoin.
#[derive(Default)]
struct Code {
    lines: Vec<String>,
}

impl Code {
    fn push(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    /// Bloc isolé : ses noms ne gênent pas les scripts de l'utilisateur.
    fn finish(self) -> Option<String> {
        if self.lines.is_empty() {
            return None;
        }
        let body = self.lines.join("\n");
        let mut head: Vec<&str> = Vec::new();
        let uses = |name: &str| body.contains(&format!("{name}("));
        let contains = uses("contains");
        if uses("text") || contains {
            head.push(TEXT);
        }
        if uses("parse") {
            head.push(PARSE);
        }
        let truthy = uses("truthy");
        if uses("empty") || truthy || uses("len") {
            head.push(EMPTY);
        }
        if truthy {
            head.push(TRUTHY);
        }
        if uses("len") {
            head.push(LEN);
        }
        if contains {
            head.push(CONTAINS);
        }
        let lines: Vec<String> = head
            .into_iter()
            .chain(body.lines())
            .map(|line| format!("  {line}"))
            .collect();
        Some(format!("{{\n{}\n}}", lines.join("\n")))
    }
}

struct Writer<'a> {
    tree: &'a Tree,
    automation: &'a Automation,
    used: BTreeSet<Vec<String>>,
    report: &'a mut Report,
}

impl Writer<'_> {
    fn lost(&mut self, step: &str, feature: &str) {
        let location = format!("{} / {step}", self.automation.name);
        let note = Note::new(location.trim_end_matches(" / "), "automation-unsupported")
            .arg("feature", feature.to_owned());
        if !self.report.ignored.contains(&note) {
            self.report.ignored.push(note);
        }
    }

    /// Nom unique dans la collection : `setNextRequest` cherche par nom.
    fn name(&self, step: &Step) -> String {
        format!("{} · {}", self.automation.name, step.id)
    }

    fn folder(mut self) -> ImportItem {
        let automation = self.automation;
        let mut steps = Vec::new();
        self.flatten(&automation.steps, &mut steps);
        let mut children = Vec::new();
        for (index, step) in steps.iter().enumerate() {
            match self.step(step, index == 0) {
                Ok(Some(item)) => children.push(item),
                Ok(None) => {}
                Err(error) => {
                    let feature = error.code.clone();
                    self.lost(&step.id, &feature);
                }
            }
        }
        if !automation.outputs.is_empty() {
            self.lost("", "outputs");
        }
        if automation.max_duration_ms.is_some() {
            self.lost("", "maxDurationMs");
        }
        let delays = automation
            .defaults
            .iter()
            .filter_map(|d| d.delay_ms.as_ref())
            .chain(steps.iter().filter_map(|s| s.delay_ms.as_ref()));
        let delay = delays
            .map(|delay| match delay {
                Delay::Fixed(ms) => *ms,
                Delay::Range { max, .. } => *max,
            })
            .chain(steps.iter().filter_map(|s| s.delay_before_ms))
            .max()
            .filter(|ms| *ms > 0);
        let mut command = format!("--folder {}", js(&automation.name));
        if let Some(ms) = delay {
            command.push_str(&format!(" --delay-request {ms}"));
            self.report
                .approximations
                .push(Note::new(&automation.name, "automation-delay").arg("ms", ms.to_string()));
        }
        let mut out = folder(new_id(), Some(automation.name.clone()));
        let docs = automation.docs.clone().unwrap_or_default();
        out.docs = Some(
            format!("{docs}\n\n`newman run collection.json {command}`")
                .trim()
                .to_owned(),
        );
        ImportItem::Folder {
            folder: out,
            children,
        }
    }

    fn flatten<'s>(&mut self, steps: &'s [Step], out: &mut Vec<&'s Step>) {
        for step in steps {
            if step.looping.is_some() {
                self.lost(&step.id, "loop");
            }
            if let Some(branches) = &step.branch {
                if step.condition.is_some() {
                    self.lost(&step.id, "if");
                }
                self.lost(&step.id, "branch");
                for branch in branches {
                    self.flatten(&branch.steps, out);
                }
                continue;
            }
            if let Some(branches) = &step.parallel {
                if step.condition.is_some() {
                    self.lost(&step.id, "if");
                }
                self.lost(&step.id, "parallel");
                for branch in branches {
                    self.flatten(&branch.steps, out);
                }
                continue;
            }
            match &step.group {
                Some(group) => {
                    if step.condition.is_some() {
                        self.lost(&step.id, "if");
                    }
                    self.flatten(&group.steps, out);
                }
                None => out.push(step),
            }
        }
    }

    /// Requête de l'étape, réglages de ses dossiers compris : elle change d'endroit.
    fn step(&mut self, step: &Step, first: bool) -> Result<Option<ImportItem>, CoreError> {
        for (feature, present) in [
            ("reauth", step.reauth.is_some()),
            ("retry", step.retry.is_some()),
            ("rateLimit", step.rate_limit.is_some()),
            ("outputs", !step.outputs.is_empty()),
        ] {
            if present {
                self.lost(&step.id, feature);
            }
        }
        let request = step_request(self.tree, self.automation, step)?;
        let node = rename_references(&request.item.to_node());
        let kind = Kind::of(&request.path)
            .ok_or_else(|| CoreError::new("item-unknown").arg("path", request.path.as_str()))?;
        let mut item = Item::from_node(kind, node)?;

        let mut pre = Code::default();
        let mut scripts: Vec<Scripts> = Vec::new();
        let mut headers: Vec<KeyValue> = Vec::new();
        let mut auth = None;
        if first {
            for input in &self.automation.inputs {
                let name = js(&variable(&["inputs".to_owned(), input.name.clone()]));
                match &input.default {
                    Some(value) if !input.secret => pre.push(format!(
                        "if (!pm.variables.has({name})) pm.collectionVariables.set({name}, {});",
                        js(value)
                    )),
                    _ => {}
                }
            }
        }
        // Sans la racine : le dossier exporté en hérite déjà.
        let root = format!("{}/_folder.yaml", crate::import::ROOT);
        let mut dialect = None;
        for (path, ancestor) in crate::request::folder_chain(self.tree.storage(), &request.path)? {
            dialect = ancestor
                .scripts
                .as_ref()
                .and_then(|s| s.dialect.clone())
                .or(dialect);
            if path == root {
                continue;
            }
            headers.retain(|h| {
                !ancestor
                    .headers
                    .iter()
                    .any(|own| own.name.eq_ignore_ascii_case(&h.name))
            });
            headers.extend(ancestor.headers);
            if let Some(own) = ancestor.auth.filter(|a| !a.is_inherit()) {
                auth = Some(own);
            }
            for variable in ancestor.variables.iter().filter(|v| v.enabled) {
                pre.push(set_local(
                    &variable.name,
                    variable.value.as_deref().unwrap_or(""),
                ));
            }
            scripts.extend(ancestor.scripts.map(|s| with_dialect(s, &dialect)));
        }
        for (name, value) in &step.with.0 {
            pre.push(set_local(name, &rename_text(value)));
        }
        if let Some(condition) = &step.condition {
            let condition = self.condition(condition, step, None)?;
            pre.push(format!("if (!({condition})) pm.execution.skipRequest();"));
        }

        let mut post = Code::default();
        let name = self.name(step);
        let (own_headers, own_auth, own_scripts, expect) = match &mut item {
            Item::Request(r) => {
                if let Some(paginate) = &step.paginate {
                    page_request(step, paginate, &mut r.url, &mut r.params, &mut pre);
                }
                r.id = new_id();
                r.name.clone_from(&name);
                (&mut r.headers, &mut r.auth, &mut r.scripts, r.expect.take())
            }
            Item::Graphql(r) => {
                if step.paginate.is_some() {
                    self.lost(&step.id, "paginate");
                }
                r.id = new_id();
                r.name.clone_from(&name);
                (&mut r.headers, &mut r.auth, &mut r.scripts, r.expect.take())
            }
            Item::Soap(r) => {
                if step.paginate.is_some() {
                    self.lost(&step.id, "paginate");
                }
                r.id = new_id();
                r.name.clone_from(&name);
                (&mut r.headers, &mut r.auth, &mut r.scripts, r.expect.take())
            }
            _ => return Ok(None),
        };
        self.response(step, expect.as_ref(), &mut post)?;

        headers.retain(|h| {
            !own_headers
                .iter()
                .any(|own| own.name.eq_ignore_ascii_case(&h.name))
        });
        headers.append(own_headers);
        *own_headers = headers;
        if own_auth.as_ref().is_none_or(AuthConfig::is_inherit) && auth.is_some() {
            *own_auth = auth;
        }
        scripts.extend(own_scripts.take().map(|s| with_dialect(s, &dialect)));
        let location = format!("{} / {}", self.automation.name, step.id);
        let scripts: Vec<Scripts> = scripts
            .iter()
            .map(|s| convert_scripts(s, Dialect::Pm, &location, self.report))
            .collect();
        let join = |generated: Option<String>, codes: Vec<&String>| {
            let alone = codes.len() == 1;
            let mut out: Vec<String> = generated.into_iter().collect();
            // Plusieurs scripts dans un seul : chacun garde ses propres noms.
            out.extend(codes.into_iter().map(|code| {
                if alone {
                    code.clone()
                } else {
                    format!("{{\n{code}\n}}")
                }
            }));
            (!out.is_empty()).then(|| out.join("\n"))
        };
        let merged = Scripts {
            pre_request: join(
                pre.finish(),
                scripts
                    .iter()
                    .filter_map(|s| s.pre_request.as_ref())
                    .collect(),
            ),
            post_response: join(
                post.finish(),
                scripts
                    .iter()
                    .filter_map(|s| s.post_response.as_ref())
                    .collect(),
            ),
            dialect: None,
            extra: Map::new(),
        };
        if merged.pre_request.is_some() || merged.post_response.is_some() {
            *own_scripts = Some(merged);
        }
        Ok(Some(match item {
            Item::Request(request) => ImportItem::Request {
                request,
                examples: Vec::new(),
            },
            Item::Graphql(request) => ImportItem::Graphql(request),
            Item::Soap(request) => ImportItem::Soap(request),
            _ => return Ok(None),
        }))
    }

    /// Script après réponse : extraits, attentes, page suivante, arrêt.
    fn response(
        &mut self,
        step: &Step,
        expect: Option<&Expect>,
        out: &mut Code,
    ) -> Result<(), CoreError> {
        let mut own = Code::default();
        let mut may_fail = false;
        if let Some(expect) = expect {
            for check in expectations(expect) {
                own.push(check);
                may_fail = true;
            }
        }
        for (name, extractor) in &step.extract.0 {
            let Some(value) = extract_js(extractor) else {
                self.lost(&step.id, &format!("extract.{name}"));
                continue;
            };
            let target = js(&variable(&[
                "steps".to_owned(),
                step.id.clone(),
                name.clone(),
            ]));
            let value = match &extractor.default {
                Some(default) => format!("({value}) ?? {}", js(default)),
                None => value,
            };
            let mut lines = vec![format!("const value = {value};")];
            if extractor.default.is_none() {
                may_fail = true;
                lines.push(format!(
                    "if (value === undefined || value === null) failed = true;\n  pm.test({}, () => {{ pm.expect(value).to.not.equal(undefined); }});",
                    js(&format!("{}: {name}", step.id))
                ));
            }
            lines.push(format!(
                "pm.collectionVariables.set({target}, text(value));"
            ));
            if extractor.save_to == Some(SaveTo::Environment) {
                lines.push(format!("pm.environment.set({}, text(value));", js(name)));
            }
            own.push(format!("{{\n  {}\n}}", lines.join("\n  ")));
        }
        for segments in self.used.clone() {
            let [root, id, field @ ..] = segments.as_slice() else {
                continue;
            };
            if root != "steps" || *id != step.id || field.is_empty() {
                continue;
            }
            let value = match field[0].as_str() {
                "status" => "pm.response.code".to_owned(),
                "durationMs" => "pm.response.responseTime".to_owned(),
                "body" => "body".to_owned(),
                "headers" if field.len() == 2 => {
                    format!("pm.response.headers.get({})", js(&field[1]))
                }
                _ => continue,
            };
            own.push(format!(
                "pm.collectionVariables.set({}, text({value}));",
                js(&variable(&segments))
            ));
        }
        if let Some(paginate) = &step.paginate {
            self.next_page(step, paginate, &mut own)?;
        }
        if own.lines.is_empty() {
            return Ok(());
        }
        out.push("let body;");
        out.push("try { body = pm.response.json(); } catch (e) { body = undefined; }");
        if may_fail {
            out.push("let failed = false;");
        }
        out.lines.append(&mut own.lines);
        let on_error = step
            .on_error
            .or_else(|| self.automation.defaults.as_ref().and_then(|d| d.on_error))
            .unwrap_or(OnError::Stop);
        if may_fail && on_error == OnError::Stop {
            out.push("if (failed) pm.execution.setNextRequest(null);");
        }
        Ok(())
    }

    fn next_page(
        &mut self,
        step: &Step,
        paginate: &Paginate,
        out: &mut Code,
    ) -> Result<(), CoreError> {
        let position = js(&page_variable(step, paginate.kind));
        let count = js(&variable(&[
            "steps".to_owned(),
            step.id.clone(),
            "pages".to_owned(),
        ]));
        out.push(format!(
            "const pages = Number(pm.collectionVariables.get({count}) || 0) + 1;"
        ));
        let mut last = Vec::new();
        if let Some(condition) = &paginate.stop_when {
            last.push(self.condition(condition, step, Some(paginate))?);
        }
        if let Some(max) = paginate.max_pages {
            last.push(format!("pages >= {max}"));
        }
        let numbered = matches!(paginate.kind, PaginateKind::Page | PaginateKind::Offset);
        if numbered && let Some(collect) = &step.collect {
            match path_js(collect, "body") {
                Some(items) if collect.contains('*') => {
                    let full = paginate.limit.unwrap_or(1).max(1);
                    last.push(format!("{items}.length < {full}"));
                }
                Some(_) => {}
                None => self.lost(&step.id, "collect"),
            }
        }
        let next = match paginate.kind {
            PaginateKind::Page | PaginateKind::Offset => {
                let by = if paginate.kind == PaginateKind::Page {
                    paginate.step.unwrap_or(1)
                } else {
                    paginate.limit.unwrap_or(0)
                };
                format!("Number(pm.collectionVariables.get({position})) + {by}")
            }
            PaginateKind::LinkHeader => {
                "(/<([^>]+)>\\s*;[^,]*rel=\"?next\"?/i.exec(pm.response.headers.get(\"Link\") || \"\") || [])[1]"
                    .to_owned()
            }
            PaginateKind::Relay => {
                self.lost(&step.id, "paginate");
                "undefined".to_owned()
            }
            PaginateKind::Cursor | PaginateKind::NextUrl => {
                let next = paginate.next_from.as_ref().map(|n| n.extractor().into_owned());
                match next.as_ref().and_then(extract_js) {
                    Some(value) => value,
                    None => {
                        self.lost(&step.id, "nextFrom");
                        "undefined".to_owned()
                    }
                }
            }
        };
        let last = if last.is_empty() {
            "false".to_owned()
        } else {
            last.join(" || ")
        };
        if matches!(
            paginate.kind,
            PaginateKind::LinkHeader | PaginateKind::NextUrl
        ) {
            // L'adresse peut être relative. Vers une autre origine, on s'arrête :
            // les en-têtes d'authentification partiraient avec.
            out.push(format!(
                "const current = pm.request.url.toString();\nconst found = {last} ? undefined : {next};\nconst next = found && require(\"url\").resolve(current, text(found));\nconst origin = (url) => /^[a-z]+:\\/\\/[^/?#]*/i.exec(url)[0];\nif (next && origin(next) !== origin(current)) throw new Error(\"other origin: \" + next);"
            ));
        } else {
            out.push(format!("const next = {last} ? undefined : {next};"));
        }
        out.push(format!(
            "if (next === undefined || next === null || next === false || next === \"\") {{\n  pm.collectionVariables.unset({position});\n  pm.collectionVariables.unset({count});\n}} else {{\n  pm.collectionVariables.set({position}, text(next));\n  pm.collectionVariables.set({count}, String(pages));\n  pm.execution.setNextRequest({});\n}}",
            js(&self.name(step))
        ));
        Ok(())
    }

    /// Condition `{{ … }}` en JavaScript. `page` : l'étape paginée dont la
    /// réponse est sous la main.
    fn condition(
        &mut self,
        source: &str,
        step: &Step,
        page: Option<&Paginate>,
    ) -> Result<String, CoreError> {
        let expr = Expr::parse(source)?;
        let mut unknown = false;
        let out = boolean(&expr, &mut |reference| {
            let value = reference_js(reference, step, page);
            unknown |= value.is_none();
            value.unwrap_or_else(|| "undefined".to_owned())
        });
        if unknown {
            self.lost(&step.id, source);
        }
        Ok(out)
    }
}

fn set_local(name: &str, value: &str) -> String {
    // Une valeur simple n'a rien à remplacer.
    let value = if value.contains("{{") {
        format!("pm.variables.replaceIn({})", js(value))
    } else {
        js(value)
    };
    format!("pm.variables.set({}, {value});", js(name))
}

fn page_variable(step: &Step, kind: PaginateKind) -> String {
    let field = match kind {
        PaginateKind::Page => "number",
        PaginateKind::Offset => "offset",
        PaginateKind::Cursor | PaginateKind::Relay => "cursor",
        PaginateKind::LinkHeader | PaginateKind::NextUrl => "url",
    };
    variable(&[
        "steps".to_owned(),
        step.id.clone(),
        "page".to_owned(),
        field.to_owned(),
    ])
}

/// Met la position de la page dans la requête, comme l'exécution d'u-fetch.
fn page_request(
    step: &Step,
    paginate: &Paginate,
    url: &mut String,
    params: &mut Vec<KeyValue>,
    pre: &mut Code,
) {
    let name = page_variable(step, paginate.kind);
    let quoted = js(&name);
    let mut added: Vec<(String, String)> = Vec::new();
    match paginate.kind {
        PaginateKind::Page | PaginateKind::Offset => {
            let first = match paginate.kind {
                PaginateKind::Page => paginate.start.unwrap_or(1),
                _ => paginate.start.unwrap_or(0),
            };
            pre.push(format!(
                "if (!pm.collectionVariables.has({quoted})) pm.collectionVariables.set({quoted}, \"{first}\");"
            ));
            if let Some(param) = &paginate.param {
                added.push((param.clone(), format!("{{{{{name}}}}}")));
            }
        }
        PaginateKind::Cursor => {
            // La première page se demande sans curseur.
            if let Some(param) = &paginate.param {
                pre.push(format!(
                    "if (pm.collectionVariables.has({quoted})) pm.request.url.addQueryParams([{{ key: {}, value: pm.collectionVariables.get({quoted}) }}]);",
                    js(param)
                ));
            }
        }
        // Une requête HTTP n'a pas de variables GraphQL.
        PaginateKind::Relay => {}
        PaginateKind::LinkHeader | PaginateKind::NextUrl => pre.push(format!(
            "if (pm.collectionVariables.has({quoted})) pm.request.url.update(pm.collectionVariables.get({quoted}));"
        )),
    }
    if let (Some(param), Some(limit)) = (&paginate.limit_param, paginate.limit) {
        added.push((param.clone(), limit.to_string()));
    }
    for (name, value) in added {
        *url = crate::request::without_query_param(url, &name);
        let mark = if url.contains('?') { '&' } else { '?' };
        url.push_str(&format!("{mark}{name}={value}"));
        params.retain(|p| p.name != name);
        params.push(uf_convert::ir::kv(name, value));
    }
}

/// Vérifications de `expect` : chacune note l'échec et l'affiche comme un test.
fn expectations(expect: &Expect) -> Vec<String> {
    let mut out = Vec::new();
    let mut check = |name: &str, condition: String| {
        out.push(format!(
            "if (!({condition})) failed = true;\npm.test({}, () => {{ pm.expect({condition}).to.equal(true); }});",
            js(name)
        ));
    };
    if !expect.status.is_empty() {
        let list = Value::from(expect.status.clone());
        check(
            "expect.status",
            format!("{list}.includes(pm.response.code)"),
        );
    }
    for (name, value) in &expect.headers.0 {
        check(
            &format!("expect.headers.{name}"),
            format!("pm.response.headers.get({}) === {}", js(name), js(value)),
        );
    }
    if let Some(ms) = expect.max_time_ms {
        check(
            "expect.maxTimeMs",
            format!("pm.response.responseTime <= {ms}"),
        );
    }
    out
}

/// Valeur d'un extracteur en JavaScript ; `None` : XPath, script, JSONPath à filtre.
fn extract_js(extractor: &Extractor) -> Option<String> {
    let name = || extractor.name.as_deref().map(js);
    match extractor.from {
        ExtractFrom::Body => path_js(extractor.path.as_deref()?, "body"),
        ExtractFrom::Header => Some(format!("pm.response.headers.get({})", name()?)),
        ExtractFrom::Cookie => Some(format!("pm.cookies.get({})", name()?)),
        ExtractFrom::Status => Some("pm.response.code".to_owned()),
        ExtractFrom::Regex => {
            let pattern = js(extractor.pattern.as_deref()?);
            let found = format!("(pm.response.text().match(new RegExp({pattern})) || [])");
            Some(match extractor.group {
                Some(group) => format!("{found}[{group}]"),
                None => format!("((m) => m[1] ?? m[0])({found})"),
            })
        }
        ExtractFrom::Script => None,
    }
}

fn reference_js(reference: &Reference, step: &Step, page: Option<&Paginate>) -> Option<String> {
    let segments = &reference.segments;
    let path = reference.json_path();
    let on = |root: &str| match &path {
        Some(path) => path_js(path, root),
        None => Some(root.to_owned()),
    };
    let own = segments.len() > 2 && segments[0] == "steps" && segments[1] == step.id;
    if own && page.is_some() {
        let fields: Vec<&str> = segments[2..].iter().map(String::as_str).collect();
        match fields.as_slice() {
            ["page", "body"] | ["body"] => return on("body"),
            ["status"] => return on("pm.response.code"),
            ["durationMs"] => return on("pm.response.responseTime"),
            ["headers", name] => return on(&format!("pm.response.headers.get({})", js(name))),
            ["collected"] => return None,
            _ => {}
        }
    }
    if segments[0] == "loop" || segments.last().is_some_and(|s| s == "collected") {
        return None;
    }
    let getter = if segments[0] == "inputs" {
        "pm.variables"
    } else {
        "pm.collectionVariables"
    };
    on(&format!("parse({getter}.get({}))", js(&variable(segments))))
}

type Resolve<'a> = &'a mut dyn FnMut(&Reference) -> String;

fn boolean(expr: &Expr, resolve: Resolve<'_>) -> String {
    match expr {
        Expr::Not(inner) => format!("!({})", boolean(inner, resolve)),
        Expr::And(a, b) => format!("({} && {})", boolean(a, resolve), boolean(b, resolve)),
        Expr::Or(a, b) => format!("({} || {})", boolean(a, resolve), boolean(b, resolve)),
        Expr::Compare(..) | Expr::Call(Function::Contains | Function::Empty, _) => {
            value(expr, resolve)
        }
        Expr::Literal(Value::Bool(b)) => b.to_string(),
        _ => format!("truthy({})", value(expr, resolve)),
    }
}

fn value(expr: &Expr, resolve: Resolve<'_>) -> String {
    match expr {
        Expr::Literal(value) => value.to_string(),
        Expr::Reference(reference) => resolve(reference),
        Expr::Compare(a, op, b) => {
            let op = match op {
                Op::Eq => "==",
                Op::Ne => "!=",
                Op::Lt => "<",
                Op::Le => "<=",
                Op::Gt => ">",
                Op::Ge => ">=",
            };
            format!("{} {op} {}", value(a, resolve), value(b, resolve))
        }
        Expr::Call(function, args) => {
            let name = match function {
                Function::Len => "len",
                Function::Contains => "contains",
                Function::Empty => "empty",
            };
            let args: Vec<String> = args.iter().map(|arg| value(arg, resolve)).collect();
            format!("{name}({})", args.join(", "))
        }
        other => boolean(other, resolve),
    }
}

/// `{{steps.login.token}}` → `{{steps_login_token}}` : Bruno n'accepte pas tous
/// les noms de variable.
fn rename_text(text: &str) -> String {
    let mut out = text.to_owned();
    for token in references(text) {
        let Ok(Expr::Reference(reference)) = Expr::parse(&token) else {
            continue;
        };
        if let Some(segments) = reference.plain() {
            let new = format!("{{{{{}}}}}", variable(segments));
            out = out.replace(&format!("{{{{{token}}}}}"), &new);
        }
    }
    out
}

fn rename_references(node: &Node) -> Node {
    match node {
        Node::Scalar(scalar) => {
            let mut scalar = scalar.clone();
            scalar.text = rename_text(&scalar.text);
            Node::Scalar(scalar)
        }
        Node::Seq(items) => Node::Seq(items.iter().map(rename_references).collect()),
        Node::Map(map) => Node::Map(Map(map
            .0
            .iter()
            .map(|(key, value)| (key.clone(), rename_references(value)))
            .collect())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn simple_json_paths_become_javascript() {
        assert_eq!(path_js("$.a.b", "x").unwrap(), "x?.[\"a\"]?.[\"b\"]");
        assert_eq!(path_js("$['a-b'][0]", "x").unwrap(), "x?.[\"a-b\"]?.[0]");
        assert_eq!(
            path_js("$.items[*].id", "x").unwrap(),
            "Object.values(x?.[\"items\"] ?? {}).map((v) => v?.[\"id\"]).filter((v) => v !== undefined)"
        );
        for unsupported in ["$..id", "$.a[?(@.b)]", "$.a[0:2]", "a.b"] {
            assert_eq!(path_js(unsupported, "x"), None, "{unsupported}");
        }
    }

    #[test]
    fn references_are_renamed_for_every_tool() {
        assert_eq!(
            rename_text("Bearer {{steps.login.token}} {{host}}"),
            "Bearer {{steps_login_token}} {{host}}"
        );
    }
}
