//! Runtime QuickJS d'un thread : bytecode des bibliothèques, échéance, limite
//! mémoire, contexte neuf par exécution.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rquickjs::context::EvalOptions;
use rquickjs::{
    CatchResultExt, CaughtError, Context, Ctx, Exception, Function, Module, Object, Runtime, Value,
    WriteOptions,
};

use crate::{Phase, ScriptFailure, ScriptHost, ScriptJob, ScriptResult, SendRequest};

/// API `pm.*` (module ES sans export).
const PM: &str = include_str!("../js/src/pm.js");

/// Bibliothèques regroupées (`js/dist`, produites par `cargo xtask gen`).
const LIBRARIES: &[(&str, &str)] = &[
    ("chai", include_str!("../js/dist/chai.js")),
    ("lodash", include_str!("../js/dist/lodash.js")),
    ("moment", include_str!("../js/dist/moment.js")),
    ("crypto-js", include_str!("../js/dist/crypto-js.js")),
    ("ajv", include_str!("../js/dist/ajv.js")),
    ("tv4", include_str!("../js/dist/tv4.js")),
    ("xml2js", include_str!("../js/dist/xml2js.js")),
    ("cheerio", include_str!("../js/dist/cheerio.js")),
    (
        "csv-parse/lib/sync",
        include_str!("../js/dist/csv-parse__lib__sync.js"),
    ),
    ("uuid", include_str!("../js/dist/uuid.js")),
    ("buffer", include_str!("../js/dist/buffer.js")),
    ("url", include_str!("../js/dist/url.js")),
    ("querystring", include_str!("../js/dist/querystring.js")),
    ("events", include_str!("../js/dist/events.js")),
    (
        "string_decoder",
        include_str!("../js/dist/string_decoder.js"),
    ),
    (
        "postman-collection",
        include_str!("../js/dist/postman-collection.js"),
    ),
    ("assert", include_str!("../js/dist/assert.js")),
    ("util", include_str!("../js/dist/util.js")),
    ("path", include_str!("../js/dist/path.js")),
    ("punycode", include_str!("../js/dist/punycode.js")),
    ("stream", include_str!("../js/dist/stream.js")),
];

/// Une bibliothèque CommonJS devient un module ES dont l'export par défaut est
/// `module.exports`.
fn as_module(source: &str) -> String {
    format!(
        "const module = {{ exports: {{}} }}; const exports = module.exports;\n\
         (function () {{\n{source}\n}}).call(globalThis);\n\
         export default module.exports;\n"
    )
}

/// Bytecode compilé une fois par processus (même version de QuickJS que les
/// runtimes qui le chargent).
type BytecodeCache = Mutex<HashMap<&'static str, Arc<[u8]>>>;

fn bytecode_cache() -> &'static BytecodeCache {
    static CACHE: OnceLock<BytecodeCache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

fn cached(name: &str) -> Option<Arc<[u8]>> {
    bytecode_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get(name)
        .cloned()
}

/// Évalue un module ; rend son export par défaut (`undefined` s'il n'en a pas).
fn evaluate<'js>(
    ctx: &Ctx<'js>,
    module: Module<'js, rquickjs::module::Declared>,
) -> rquickjs::Result<Value<'js>> {
    let (module, promise) = module.eval()?;
    promise.finish::<()>()?;
    Ok(module
        .get("default")
        .unwrap_or_else(|_| Value::new_undefined(ctx.clone())))
}

/// Charge le module `name` dans `ctx` : depuis le bytecode s'il existe, sinon
/// en le compilant (et en gardant son bytecode pour les contextes suivants).
fn module<'js>(ctx: &Ctx<'js>, name: &'static str) -> rquickjs::Result<Value<'js>> {
    if let Some(bytes) = cached(name) {
        // SAFETY: `bytes` sort de `Module::write` dans ce processus, avec la même
        // version de QuickJS ; il ne vient jamais d'un utilisateur ni du disque.
        #[allow(unsafe_code)]
        let module = unsafe { Module::load(ctx.clone(), &bytes)? };
        return evaluate(ctx, module);
    }
    let source = if name == "uf:pm" {
        PM.to_owned()
    } else {
        let (_, source) = LIBRARIES
            .iter()
            .find(|(lib, _)| *lib == name)
            .ok_or(rquickjs::Error::Unknown)?;
        as_module(source)
    };
    let module = Module::declare(ctx.clone(), name, source)?;
    let bytes: Arc<[u8]> = Arc::from(module.write(WriteOptions::default())?);
    bytecode_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(name, bytes);
    evaluate(ctx, module)
}

fn library_name(name: &str) -> Option<&'static str> {
    LIBRARIES
        .iter()
        .map(|(lib, _)| *lib)
        .find(|lib| *lib == name)
}

/// Échéance partagée avec le handler d'interruption.
#[derive(Debug, Default)]
struct Deadline {
    at: Mutex<Option<Instant>>,
    hit: AtomicBool,
}

impl Deadline {
    fn set(&self, at: Option<Instant>) {
        *self.at.lock().unwrap_or_else(|e| e.into_inner()) = at;
        self.hit.store(false, Ordering::Relaxed);
    }

    fn expired(&self) -> bool {
        let at = *self.at.lock().unwrap_or_else(|e| e.into_inner());
        let expired = at.is_some_and(|at| Instant::now() >= at);
        if expired {
            self.hit.store(true, Ordering::Relaxed);
        }
        expired
    }

    fn hit(&self) -> bool {
        self.hit.load(Ordering::Relaxed)
    }

    fn remaining(&self) -> Option<Duration> {
        let at = *self.at.lock().unwrap_or_else(|e| e.into_inner());
        at.map(|at| at.saturating_duration_since(Instant::now()))
    }
}

/// Erreur capturée : message, index du script (`script-<i>`) et ligne.
type Caught = (String, Option<usize>, Option<u32>);

fn caught(error: CaughtError<'_>) -> Caught {
    match error {
        CaughtError::Exception(exception) => {
            let message = exception.message().unwrap_or_default();
            let name: Option<String> = exception.as_object().get("name").ok();
            let stack = exception.stack().unwrap_or_default();
            let (source, line) = locate(&stack);
            let text = match name.as_deref() {
                Some(name) if !name.is_empty() && name != "Error" => format!("{name}: {message}"),
                _ => message,
            };
            (text, source, line)
        }
        CaughtError::Value(value) => {
            let text = value
                .as_string()
                .and_then(|s| s.to_string().ok())
                .unwrap_or_else(|| format!("{value:?}"));
            (text, None, None)
        }
        CaughtError::Error(error) => (error.to_string(), None, None),
    }
}

/// `script-3:12` dans une pile d'appels → (3, 12).
fn locate(stack: &str) -> (Option<usize>, Option<u32>) {
    let Some(at) = stack.find("script-") else {
        return (None, None);
    };
    let rest = &stack[at + "script-".len()..];
    let mut parts = rest.split(|c: char| !c.is_ascii_digit());
    let source = parts.next().and_then(|s| s.parse().ok());
    let line = parts.next().and_then(|s| s.parse().ok());
    (source, line)
}

/// Analyse un script sans l'exécuter : évalue seulement une fonction async qui
/// contient le texte, ce qui vérifie sa syntaxe et rend un éventuel diagnostic.
pub(crate) fn lint(code: &str) -> Vec<crate::ScriptDiagnostic> {
    // Même ligne que l'ouverture : les numéros de ligne restent ceux du texte édité.
    let source = format!("(async function () {{{code}\n}})");
    let worker = std::thread::Builder::new()
        .name("uf-script-lint".into())
        .stack_size(crate::STACK_SIZE)
        .spawn(move || {
            let runtime = Runtime::new()?;
            let context = Context::full(&runtime)?;
            context.with(|ctx| -> rquickjs::Result<Vec<crate::ScriptDiagnostic>> {
                let mut options = EvalOptions::default();
                options.global = true;
                options.filename = Some("script-0".into());
                match ctx
                    .eval_with_options::<Value, _>(source, options)
                    .catch(&ctx)
                {
                    Ok(_) => Ok(Vec::new()),
                    Err(error) => {
                        let (message, _, line) = caught(error);
                        Ok(vec![crate::ScriptDiagnostic {
                            message,
                            line,
                            column: None,
                        }])
                    }
                }
            })
        });
    match worker.map(|handle| handle.join()) {
        Ok(Ok(Ok(diagnostics))) => diagnostics,
        _ => vec![crate::ScriptDiagnostic {
            message: "script lint unavailable".into(),
            line: None,
            column: None,
        }],
    }
}

/// Exception d'une tâche de promesse non rattrapée.
fn from_value(value: Value<'_>) -> CaughtError<'_> {
    match value
        .as_object()
        .and_then(|o| Exception::from_object(o.clone()))
    {
        Some(exception) => CaughtError::Exception(exception),
        None => CaughtError::Value(value),
    }
}

fn failure((message, source, line): Caught, fallback: Option<usize>) -> ScriptFailure {
    ScriptFailure {
        code: "script-error".into(),
        message,
        origin: String::new(),
        source: source.or(fallback),
        line,
    }
}

/// Runtime d'un thread.
pub(crate) struct Sandbox {
    runtime: Option<Runtime>,
    deadline: Arc<Deadline>,
}

impl std::fmt::Debug for Sandbox {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sandbox").finish_non_exhaustive()
    }
}

impl Sandbox {
    pub(crate) fn new() -> Self {
        Self {
            runtime: None,
            deadline: Arc::new(Deadline::default()),
        }
    }

    fn runtime(&mut self) -> rquickjs::Result<Runtime> {
        if let Some(runtime) = &self.runtime {
            return Ok(runtime.clone());
        }
        let runtime = Runtime::new()?;
        let deadline = self.deadline.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || deadline.expired())));
        runtime.set_max_stack_size(4 * 1024 * 1024);
        self.runtime = Some(runtime.clone());
        Ok(runtime)
    }

    /// Exécute les scripts du job.
    pub(crate) fn run(&mut self, job: &ScriptJob, host: &Arc<dyn ScriptHost>) -> ScriptResult {
        let outcome = self.runtime().and_then(|runtime| {
            runtime.set_memory_limit(job.limits.memory);
            self.deadline.set(Some(Instant::now() + job.limits.timeout));
            let context = Context::full(&runtime)?;
            let result = context.with(|ctx| execute(&ctx, job, host, &self.deadline));
            drop(context);
            runtime.set_memory_limit(0);
            Ok(result)
        });
        let timed_out = self.deadline.hit();
        self.deadline.set(None);
        let mut result = match outcome {
            Ok(Ok(result)) => result,
            Ok(Err(error)) => ScriptResult {
                errors: vec![failure(error, None)],
                ..ScriptResult::default()
            },
            Err(error) => ScriptResult {
                errors: vec![failure((error.to_string(), None, None), None)],
                ..ScriptResult::default()
            },
        };
        let out_of_memory = result
            .errors
            .iter()
            .any(|e| e.message.contains("out of memory") || e.message.contains("Allocation"));
        if timed_out || out_of_memory {
            // Le runtime peut être dans un état partiel : on en reprend un neuf.
            self.runtime = None;
            let code = if timed_out {
                "script-timeout"
            } else {
                "script-memory"
            };
            result
                .errors
                .retain(|e| e.code != "script-error" || e.source.is_some());
            match result.errors.last_mut() {
                Some(error) => error.code = code.into(),
                None => result.errors.push(ScriptFailure {
                    code: code.into(),
                    message: String::new(),
                    origin: String::new(),
                    source: None,
                    line: None,
                }),
            }
        }
        for error in &mut result.errors {
            let source = error.source.and_then(|i| job.sources.get(i));
            if let Some(source) = source.or(job.sources.last()) {
                error.origin = source.origin.clone();
            }
        }
        result
    }
}

/// Réponse de l'hôte au script : `{value}` ou `{error}`.
fn answer(result: Result<serde_json::Value, String>) -> String {
    match result {
        Ok(value) => serde_json::json!({ "value": value }),
        Err(error) => serde_json::json!({ "error": error }),
    }
    .to_string()
}

/// `uf.xml` et `uf.soap` (plan 46). `text` est la réponse ; `contentType` permet
/// d'en sortir l'enveloppe si elle a des pièces jointes.
fn read_xml(payload: &str) -> String {
    use serde_json::{Value, json};
    let read = || -> Result<Value, String> {
        let call: Value = serde_json::from_str(payload).map_err(|e| e.to_string())?;
        let field = |name: &str| call[name].as_str().unwrap_or_default();
        let text = match uf_soap::mtom::envelope(field("contentType"), field("text").as_bytes()) {
            Some(Ok(envelope)) => envelope,
            _ => field("text").to_owned(),
        };
        match field("op") {
            "xpath" => {
                let namespaces: Vec<(String, String)> = call["namespaces"]
                    .as_object()
                    .into_iter()
                    .flatten()
                    .filter_map(|(prefix, uri)| Some((prefix.clone(), uri.as_str()?.to_owned())))
                    .collect();
                uf_soap::xpath::evaluate(field("path"), &text, &namespaces)
                    .map(Option::unwrap_or_default)
                    .map_err(|e| e.to_string())
            }
            "fault" => Ok(
                uf_soap::envelope::fault(&text).map_or(Value::Null, |fault| {
                    json!({
                        "code": fault.code,
                        "subcode": fault.subcode,
                        "reason": fault.reason,
                        "actor": fault.actor,
                        "detail": fault.detail,
                    })
                }),
            ),
            _ => uf_soap::envelope::body_json(&text).map_err(|e| e.to_string()),
        }
    };
    match read() {
        Ok(value) => json!({ "value": value }),
        Err(error) => json!({ "error": error }),
    }
    .to_string()
}

fn install_host<'js>(
    ctx: &Ctx<'js>,
    host: &Arc<dyn ScriptHost>,
    deadline: &Arc<Deadline>,
) -> rquickjs::Result<()> {
    let object = Object::new(ctx.clone())?;
    object.set(
        "lib",
        Function::new(
            ctx.clone(),
            |ctx: Ctx<'js>, name: String| -> rquickjs::Result<Value<'js>> {
                match library_name(&name) {
                    Some(name) => module(&ctx, name),
                    None => Ok(Value::new_undefined(ctx)),
                }
            },
        )?,
    )?;
    let local = host.clone();
    object.set(
        "local",
        Function::new(ctx.clone(), move |path: String| local.local_library(&path))?,
    )?;
    let send = host.clone();
    object.set(
        "send",
        Function::new(ctx.clone(), move |payload: String| -> String {
            let answer = match serde_json::from_str::<SendRequest>(&payload) {
                Ok(request) => match send.send(&request) {
                    Ok(response) => serde_json::to_value(response).unwrap_or_default(),
                    Err(error) => serde_json::json!({ "error": error }),
                },
                Err(error) => serde_json::json!({ "error": error.to_string() }),
            };
            answer.to_string()
        })?,
    )?;
    object.set(
        "xml",
        Function::new(ctx.clone(), |payload: String| -> String {
            read_xml(&payload)
        })?,
    )?;
    let rng = std::cell::RefCell::new(uf_vars::dynamic::Rng::new(uf_vars::dynamic::seed()));
    object.set(
        "dynamic",
        Function::new(ctx.clone(), move |name: String| {
            uf_vars::dynamic::generate(&name, &mut rng.borrow_mut())
        })?,
    )?;
    let jar = host.clone();
    object.set(
        "cookies",
        Function::new(ctx.clone(), move |payload: String| -> String {
            answer(
                serde_json::from_str(&payload)
                    .map_err(|e| e.to_string())
                    .and_then(|call| jar.cookies(&call)),
            )
        })?,
    )?;
    let live = host.clone();
    let left = deadline.clone();
    object.set(
        "realtime",
        Function::new(ctx.clone(), move |payload: String| -> String {
            answer(
                serde_json::from_str::<serde_json::Value>(&payload)
                    .map_err(|e| e.to_string())
                    .and_then(|mut call| {
                        // Une attente ne dépasse jamais le temps laissé au script.
                        let asked = call["timeoutMs"].as_u64().unwrap_or(5000);
                        let left = left.remaining().map_or(asked, |d| d.as_millis() as u64);
                        call["timeoutMs"] = asked.min(left).into();
                        live.realtime(&call)
                    }),
            )
        })?,
    )?;
    let sleep = deadline.clone();
    object.set(
        "sleep",
        Function::new(ctx.clone(), move |ms: f64| {
            let wanted = Duration::from_secs_f64(ms.max(0.0) / 1000.0);
            let wait = sleep.remaining().map_or(wanted, |left| wanted.min(left));
            std::thread::sleep(wait);
        })?,
    )?;
    ctx.globals().set("__uf_host", object)
}

/// Contexte transmis à `__uf.start` : celui du job, plus le dialecte et la phase.
fn context_json(job: &ScriptJob) -> Result<String, Caught> {
    let mut context =
        serde_json::to_value(&job.context).map_err(|e| (e.to_string(), None, None))?;
    if let Some(object) = context.as_object_mut() {
        object.insert(
            "dialect".into(),
            serde_json::to_value(job.dialect).unwrap_or_default(),
        );
        if let Some(info) = object.get_mut("info").and_then(|i| i.as_object_mut()) {
            info.insert("eventName".into(), job.phase.event_name().into());
        }
    }
    Ok(context.to_string())
}

fn execute(
    ctx: &Ctx<'_>,
    job: &ScriptJob,
    host: &Arc<dyn ScriptHost>,
    deadline: &Arc<Deadline>,
) -> Result<ScriptResult, Caught> {
    install_host(ctx, host, deadline)
        .catch(ctx)
        .map_err(caught)?;
    module(ctx, "uf:pm").catch(ctx).map_err(caught)?;

    let uf: Object = ctx.globals().get("__uf").catch(ctx).map_err(caught)?;
    let start: Function = uf.get("start").catch(ctx).map_err(caught)?;
    start
        .call::<_, ()>((context_json(job)?,))
        .catch(ctx)
        .map_err(caught)?;
    let tick: Function = uf.get("tick").catch(ctx).map_err(caught)?;

    let mut errors = Vec::new();
    for (index, source) in job.sources.iter().enumerate() {
        if source.code.trim().is_empty() {
            continue;
        }
        let code = format!(
            "__uf.run({index}, async function () {{{}\n}});",
            source.code
        );
        let mut options = EvalOptions::default();
        options.global = true;
        options.strict = false;
        options.filename = Some(format!("script-{index}"));
        if let Err(error) = ctx.eval_with_options::<(), _>(code, options).catch(ctx) {
            errors.push(failure(caught(error), Some(index)));
            if deadline.hit() {
                break;
            }
            continue;
        }
        // Promesses, puis minuteries, jusqu'à ce qu'il ne reste rien.
        loop {
            while let Err(error) = ctx.drain_jobs() {
                let error = match error.into_value(ctx) {
                    Ok(value) => from_value(value),
                    Err(error) => CaughtError::Error(error),
                };
                errors.push(failure(caught(error), Some(index)));
                if deadline.hit() {
                    break;
                }
            }
            if deadline.hit() {
                break;
            }
            match tick.call::<_, bool>(()).catch(ctx) {
                Ok(true) => {}
                Ok(false) => break,
                Err(error) => {
                    errors.push(failure(caught(error), Some(index)));
                    break;
                }
            }
        }
        if deadline.hit() {
            break;
        }
    }
    if deadline.hit() {
        return Ok(ScriptResult {
            errors,
            ..ScriptResult::default()
        });
    }

    let finish: Function = uf.get("finish").catch(ctx).map_err(caught)?;
    let json: String = finish.call(()).catch(ctx).map_err(caught)?;
    let mut result: ScriptResult =
        serde_json::from_str(&json).map_err(|e| (e.to_string(), None, None))?;
    for error in &mut result.errors {
        error.code = "script-error".into();
    }
    result.errors.extend(errors);
    if job.phase == Phase::PostResponse {
        result.request = None;
    }
    Ok(result)
}
