// API des scripts (plan 26) : `pm.*`, objets hérités de Postman, dialectes
// insomnia, bru et jetbrains. Évalué dans un contexte QuickJS neuf pour chaque
// exécution ; l'hôte (uf-script) expose :
//   __uf_host.lib(name)       → exports d'une bibliothèque embarquée (ou undefined)
//   __uf_host.local(path)     → source d'une bibliothèque de la collection (ou null)
//   __uf_host.send(json)      → réponse JSON d'une requête `pm.sendRequest`
//   __uf_host.xml(json)       → XPath, Fault ou corps SOAP d'un texte XML
//   __uf_host.dynamic(name)   → valeur d'une variable `$random*` (ou null)
//   __uf_host.cookies(json)   → lit ou modifie les cookies de la collection
//   __uf_host.sleep(ms)       → attend (borné par l'échéance du script)
// et appelle `__uf.start(json)`, `__uf.run(i, fn)`, `__uf.tick()`, `__uf.finish()`.

const host = globalThis.__uf_host;
delete globalThis.__uf_host;

// ---------------------------------------------------------------- utilitaires

const hasOwn = (o, k) => Object.prototype.hasOwnProperty.call(o, k);
const isObject = (v) => v !== null && typeof v === "object";
const isFunction = (v) => typeof v === "function";

function stringify(value) {
  if (typeof value === "string") return value;
  if (value === undefined) return "undefined";
  if (typeof value === "function") return value.toString();
  if (value instanceof Error) return `${value.name}: ${value.message}`;
  try {
    const seen = new WeakSet();
    return JSON.stringify(value, (_, v) => {
      if (isObject(v)) {
        if (seen.has(v)) return "[Circular]";
        seen.add(v);
      }
      if (typeof v === "bigint") return v.toString();
      return v;
    });
  } catch {
    return String(value);
  }
}

// Valeur stockée dans un fichier de variables : texte tel quel, le reste en JSON.
function persisted(value) {
  if (value === undefined || value === null) return value === null ? "null" : "";
  if (typeof value === "string") return value;
  if (typeof value === "number" || typeof value === "boolean") return String(value);
  return stringify(value);
}

// Ligne d'une erreur dans le script `index` (fichier `script-<index>`).
function where(error) {
  const stack = error && typeof error.stack === "string" ? error.stack : "";
  const match = /script-(\d+):(\d+)/.exec(stack);
  return match ? { source: Number(match[1]), line: Number(match[2]) } : {};
}

function message(error) {
  if (error instanceof Error) {
    return error.name && error.name !== "Error" && error.name !== "AssertionError"
      ? `${error.name}: ${error.message}`
      : error.message;
  }
  return stringify(error);
}

// ---------------------------------------------------------------- état de l'exécution

const state = {
  context: null,
  tests: [],
  logs: [],
  changes: [],
  outputs: [],
  sent: [],
  errors: [],
  nextRequest: undefined,
  skip: false,
  pendingTests: 0,
  source: 0,
  visualizer: null,
};

// ---------------------------------------------------------------- bibliothèques

const libraryCache = Object.create(null);
const libraryNames = {
  chai: "chai",
  lodash: "lodash",
  moment: "moment",
  "crypto-js": "crypto-js",
  ajv: "ajv",
  tv4: "tv4",
  xml2js: "xml2js",
  cheerio: "cheerio",
  "csv-parse/lib/sync": "csv-parse/lib/sync",
  "csv-parse/sync": "csv-parse/lib/sync",
  uuid: "uuid",
  buffer: "buffer",
  url: "url",
  querystring: "querystring",
  events: "events",
  string_decoder: "string_decoder",
  "postman-collection": "postman-collection",
  assert: "assert",
  util: "util",
  path: "path",
  punycode: "punycode",
  stream: "stream",
};

const loading = new Set();

function library(name) {
  const key = libraryNames[name];
  if (!key) return undefined;
  if (!(key in libraryCache)) {
    // Une bibliothèque qui lit son propre global pendant son chargement (`_`
    // pour lodash) voit `undefined` au lieu de relancer le chargement.
    if (loading.has(key)) return undefined;
    loading.add(key);
    try {
      const exports = host.lib(key);
      libraryCache[key] = key === "chai" ? setupChai(exports) : exports;
    } finally {
      loading.delete(key);
    }
  }
  return libraryCache[key];
}

function builtin(name) {
  if (name === "atob") return globalThis.atob;
  if (name === "btoa") return globalThis.btoa;
  if (name === "timers")
    return { setTimeout, clearTimeout, setInterval, clearInterval, setImmediate };
  return library(name);
}

function requireModule(name) {
  const lib = builtin(String(name));
  if (lib === undefined) throw new Error(`Cannot find module '${name}'`);
  return lib;
}

const localCache = Object.create(null);
function requireLocal(path) {
  const name = String(path);
  if (name.startsWith("npm:") || name.startsWith("jsr:")) {
    throw new Error(`Package '${name}' is not available offline`);
  }
  const builtinLib = builtin(name);
  if (builtinLib !== undefined) return builtinLib;
  if (name in localCache) return localCache[name].exports;
  const source = host.local(name);
  if (source === null || source === undefined) throw new Error(`Cannot find module '${name}'`);
  const module = { exports: {} };
  localCache[name] = module;
  // oxlint-disable-next-line no-eval -- pm.require exécute le code local de la collection, dans le sandbox QuickJS.
  const factory = (0, eval)(`(function (module, exports, require, pm) {\n${source}\n})`);
  factory(module, module.exports, requireLocal, pm);
  return module.exports;
}

// ---------------------------------------------------------------- chai et assertions Postman

function setupChai(chai) {
  chai.use((chaiLib, utils) => {
    const { Assertion } = chaiLib;
    const isResponse = (o) => o instanceof Response;
    const isRequest = (o) => o instanceof Request;
    const classes = {
      info: [100, 199],
      success: [200, 299],
      redirection: [300, 399],
      clientError: [400, 499],
      serverError: [500, 599],
      error: [400, 599],
    };
    for (const [name, [lo, hi]] of Object.entries(classes)) {
      Assertion.addProperty(name, function () {
        const code = this._obj && this._obj.code;
        this.assert(
          code >= lo && code <= hi,
          `expected response code to be ${lo / 100}XX but found ${code}`,
          `expected response code to not be ${lo / 100}XX but found ${code}`,
        );
      });
    }
    const exact = {
      accepted: 202,
      withoutContent: 204,
      badRequest: 400,
      unauthorized: 401,
      unauthorised: 401,
      forbidden: 403,
      notFound: 404,
      notAcceptable: 406,
      rateLimited: 429,
    };
    for (const [name, code] of Object.entries(exact)) {
      Assertion.addProperty(name, function () {
        const actual = this._obj && this._obj.code;
        this.assert(
          actual === code,
          `expected response code to be ${code} but found ${actual}`,
          `expected response code to not be ${code} but found ${actual}`,
        );
      });
    }
    Assertion.overwriteProperty(
      "ok",
      (_super) =>
        function () {
          if (isResponse(this._obj)) {
            const code = this._obj.code;
            this.assert(
              code === 200,
              `expected response code to be 200 but found ${code}`,
              `expected response code to not be 200 but found ${code}`,
            );
          } else {
            _super.call(this);
          }
        },
    );
    Assertion.addMethod("status", function (expected) {
      const obj = this._obj;
      if (typeof expected === "number") {
        this.assert(
          obj.code === expected,
          `expected response to have status code ${expected} but got ${obj.code}`,
          `expected response to not have status code ${expected}`,
        );
      } else {
        this.assert(
          obj.status === expected,
          `expected response to have status reason '${expected}' but got '${obj.status}'`,
          `expected response to not have status reason '${expected}'`,
        );
      }
    });
    Assertion.addMethod("statusCodeClass", function (cls) {
      const code = this._obj.code;
      this.assert(
        Math.floor(code / 100) === cls,
        `expected response code to be ${cls}XX but found ${code}`,
        `expected response code to not be ${cls}XX but found ${code}`,
      );
    });
    Assertion.addMethod("header", function (name, value) {
      const headers = this._obj.headers;
      const present = headers.has(name);
      if (arguments.length < 2) {
        this.assert(
          present,
          `expected response to have header with key '${name}'`,
          `expected response to not have header with key '${name}'`,
        );
      } else {
        const actual = headers.get(name);
        this.assert(
          present && String(actual) === String(value),
          `expected '${name}' response header to be '${value}' but got '${actual}'`,
          `expected '${name}' response header to not be '${value}'`,
        );
      }
    });
    Assertion.addProperty("withBody", function () {
      const text = this._obj.text();
      this.assert(
        text.length > 0,
        "expected response to have content in body",
        "expected response to not have content in body",
      );
    });
    Assertion.addMethod("body", function (expected) {
      const text = this._obj.text();
      if (arguments.length === 0) {
        this.assert(
          text.length > 0,
          "expected response to have content in body",
          "expected response to not have content in body",
        );
      } else if (expected instanceof RegExp) {
        this.assert(
          expected.test(text),
          `expected response body text to match ${expected}`,
          `expected response body text to not match ${expected}`,
        );
      } else if (typeof expected === "string") {
        this.assert(
          text === expected,
          `expected response body to equal '${expected}' but got '${text}'`,
          `expected response body to not equal '${expected}'`,
        );
      } else {
        let json;
        try {
          json = JSON.parse(text);
        } catch {
          json = undefined;
        }
        this.assert(
          utils.eql(json, expected),
          "expected response body json to equal the given object",
          "expected response body json to not equal the given object",
        );
      }
    });
    Assertion.addProperty("json", function () {
      let ok = true;
      try {
        JSON.parse(this._obj.text());
      } catch {
        ok = false;
      }
      this.assert(
        ok,
        "expected response body to be a valid json",
        "expected response body to not be a valid json",
      );
    });
    Assertion.addMethod("jsonBody", function (path, value) {
      let json;
      try {
        json = JSON.parse(this._obj.text());
      } catch {
        json = undefined;
      }
      if (arguments.length === 0) {
        this.assert(
          json !== undefined,
          "expected response body to be a valid json",
          "expected response body to not be a valid json",
        );
        return;
      }
      if (isObject(path)) {
        this.assert(
          utils.eql(json, path),
          "expected response body json to equal the given object",
          "expected response body json to not equal the given object",
        );
        return;
      }
      const lodash = library("lodash");
      const has = lodash.has(json, path);
      if (arguments.length === 1) {
        this.assert(
          has,
          `expected response body json to have path '${path}'`,
          `expected response body json to not have path '${path}'`,
        );
      } else {
        const actual = lodash.get(json, path);
        this.assert(
          has && utils.eql(actual, value),
          `expected response body json at '${path}' to contain ${stringify(value)} but got ${stringify(actual)}`,
          `expected response body json at '${path}' to not contain ${stringify(value)}`,
        );
      }
    });
    Assertion.addMethod("jsonSchema", function (schema, options) {
      let target = this._obj;
      if (isResponse(target)) target = target.json();
      const Ajv = library("ajv");
      const ajv = new (Ajv.default || Ajv)({
        allErrors: true,
        strict: false,
        logger: false,
        ...options,
      });
      const valid = ajv.validate(schema, target);
      const details = valid ? "" : ajv.errorsText(ajv.errors);
      this.assert(
        valid,
        `expected data to satisfy schema but found error: ${details}`,
        "expected data to not satisfy schema",
      );
    });
    Assertion.addMethod("cookie", function (name, value) {
      const cookies = this._obj.cookies;
      const present = cookies.has(name);
      if (arguments.length < 2) {
        this.assert(
          present,
          `expected response to have cookie '${name}'`,
          `expected response to not have cookie '${name}'`,
        );
      } else {
        const actual = cookies.get(name);
        this.assert(
          present && actual === value,
          `expected cookie '${name}' to have value '${value}' but got '${actual}'`,
          `expected cookie '${name}' to not have value '${value}'`,
        );
      }
    });
    Assertion.addProperty("responseTime", function () {
      utils.flag(this, "object", this._obj.responseTime);
    });
    Assertion.addProperty("responseSize", function () {
      utils.flag(this, "object", this._obj.responseSize);
    });
    Assertion.addMethod("mediaType", function (expected) {
      const type = String(this._obj.headers.get("content-type") || "");
      this.assert(
        type.toLowerCase().startsWith(String(expected).toLowerCase()),
        `expected response to have media type '${expected}' but got '${type}'`,
        `expected response to not have media type '${expected}'`,
      );
    });
    Assertion.addProperty("charset", function () {
      const type = String(this._obj.headers.get("content-type") || "");
      const m = /charset=([^;]+)/i.exec(type);
      utils.flag(this, "object", m ? m[1].trim() : undefined);
    });
    void isRequest;
  });
  return chai;
}

// ---------------------------------------------------------------- SDK : listes de propriétés

class PropertyList {
  constructor(items, options) {
    this.members = [];
    this._caseInsensitive = Boolean(options && options.caseInsensitive);
    if (Array.isArray(items)) for (const item of items) this.add(item);
  }
  _key(k) {
    return this._caseInsensitive ? String(k).toLowerCase() : String(k);
  }
  _normalize(item) {
    if (typeof item === "string") {
      const i = item.indexOf(this._caseInsensitive ? ":" : "=");
      return i < 0
        ? { key: item.trim(), value: "" }
        : { key: item.slice(0, i).trim(), value: item.slice(i + 1).trim() };
    }
    const value = item.value === undefined ? "" : item.value;
    const out = { key: item.key !== undefined ? item.key : item.name, value };
    if (item.disabled) out.disabled = true;
    if (item.type) out.type = item.type;
    if (item.src) out.src = item.src;
    if (item.description) out.description = item.description;
    return out;
  }
  add(item) {
    if (item === undefined || item === null) return;
    this.members.push(this._normalize(item));
  }
  append(item) {
    this.add(item);
  }
  prepend(item) {
    this.members.unshift(this._normalize(item));
  }
  insert(item, before) {
    const i = before === undefined ? -1 : this.indexOf(before);
    if (i < 0) this.add(item);
    else this.members.splice(i, 0, this._normalize(item));
  }
  insertAfter(item, after) {
    const i = after === undefined ? -1 : this.indexOf(after);
    if (i < 0) this.add(item);
    else this.members.splice(i + 1, 0, this._normalize(item));
  }
  upsert(item) {
    const normalized = this._normalize(item);
    const existing = this.one(normalized.key);
    if (existing) {
      Object.assign(existing, normalized);
      return false;
    }
    this.members.push(normalized);
    return true;
  }
  remove(predicate, context) {
    if (typeof predicate === "function") {
      this.members = this.members.filter((m) => !predicate.call(context, m));
    } else if (isObject(predicate)) {
      this.members = this.members.filter(
        (m) => m !== predicate && this._key(m.key) !== this._key(predicate.key),
      );
    } else {
      const key = this._key(predicate);
      this.members = this.members.filter((m) => this._key(m.key) !== key);
    }
  }
  clear() {
    this.members = [];
  }
  populate(items) {
    if (Array.isArray(items)) for (const item of items) this.add(item);
  }
  repopulate(items) {
    this.clear();
    this.populate(items);
  }
  assimilate(source, prune) {
    const items = source instanceof PropertyList ? source.members : source;
    if (prune) this.clear();
    if (Array.isArray(items)) for (const item of items) this.upsert(item);
  }
  one(key) {
    const k = this._key(key);
    for (let i = this.members.length - 1; i >= 0; i--) {
      if (this._key(this.members[i].key) === k) return this.members[i];
    }
    return undefined;
  }
  get(key) {
    const k = this._key(key);
    for (let i = this.members.length - 1; i >= 0; i--) {
      const m = this.members[i];
      if (!m.disabled && this._key(m.key) === k) return m.value;
    }
    return undefined;
  }
  has(key, value) {
    if (isObject(key)) return this.members.includes(key);
    const k = this._key(key);
    return this.members.some(
      (m) => !m.disabled && this._key(m.key) === k && (value === undefined || m.value === value),
    );
  }
  idx(i) {
    return this.members[i];
  }
  indexOf(item) {
    if (isObject(item)) return this.members.indexOf(item);
    const k = this._key(item);
    return this.members.findIndex((m) => this._key(m.key) === k);
  }
  count() {
    return this.members.length;
  }
  all() {
    return this.members.slice();
  }
  each(fn, context) {
    this.members.forEach((m, i) => fn.call(context, m, i));
  }
  map(fn, context) {
    return this.members.map((m, i) => fn.call(context, m, i));
  }
  filter(fn, context) {
    return this.members.filter((m, i) => fn.call(context, m, i));
  }
  find(fn, context) {
    return this.members.find((m, i) => fn.call(context, m, i));
  }
  reduce(fn, acc, context) {
    return this.members.reduce((a, m, i) => fn.call(context, a, m, i), acc);
  }
  eachParent() {}
  toObject(excludeDisabled, caseSensitive, multiValue) {
    const out = {};
    for (const m of this.members) {
      if (excludeDisabled && m.disabled) continue;
      const key =
        caseSensitive === false || (caseSensitive === undefined && this._caseInsensitive)
          ? String(m.key).toLowerCase()
          : m.key;
      if (multiValue && hasOwn(out, key)) {
        out[key] = [].concat(out[key], m.value);
      } else {
        out[key] = m.value;
      }
    }
    return out;
  }
  toJSON() {
    return this.members.map((m) => ({ ...m }));
  }
  get length() {
    return this.members.length;
  }
  [Symbol.iterator]() {
    return this.members[Symbol.iterator]();
  }
}

class HeaderList extends PropertyList {
  constructor(items) {
    super(Array.isArray(items) ? items : [], { caseInsensitive: true });
  }
  toString() {
    return this.members
      .filter((m) => !m.disabled)
      .map((m) => `${m.key}: ${m.value}\r\n`)
      .join("");
  }
}

class QueryParamList extends PropertyList {
  toString() {
    return this.members
      .filter((m) => !m.disabled)
      .map((m) => (m.value === null || m.value === undefined ? m.key : `${m.key}=${m.value}`))
      .join("&");
  }
}

// ---------------------------------------------------------------- SDK : URL

function parseQuery(text) {
  if (!text) return [];
  return text
    .split("&")
    .filter((part) => part.length > 0)
    .map((part) => {
      const i = part.indexOf("=");
      return i < 0
        ? { key: part, value: null }
        : { key: part.slice(0, i), value: part.slice(i + 1) };
    });
}

class Url {
  constructor(value) {
    this.update(value);
  }
  update(source) {
    // Une `Url` de `postman-collection` passe par sa forme JSON.
    const foreign = !(source instanceof Url) && isObject(source) && isFunction(source.toJSON);
    const value = foreign ? source.toJSON() : source;
    if (isObject(value) && !(value instanceof Url)) {
      if (value.raw !== undefined) return this.update(value.raw);
      this.protocol = value.protocol;
      this.host = Array.isArray(value.host)
        ? value.host
        : value.host
          ? String(value.host).split(".")
          : [];
      this.port = value.port;
      this.path = Array.isArray(value.path)
        ? value.path
        : value.path
          ? String(value.path)
              .split("/")
              .filter((p, i) => i > 0 || p)
          : [];
      this.query = new QueryParamList(value.query || []);
      this.hash = value.hash;
      this.auth = value.auth;
      this.variables = new PropertyList(value.variable || []);
      return;
    }
    let text = String(value === undefined || value === null ? "" : value);
    this.hash = undefined;
    const hashIndex = text.indexOf("#");
    if (hashIndex >= 0) {
      this.hash = text.slice(hashIndex + 1);
      text = text.slice(0, hashIndex);
    }
    let queryText = "";
    const queryIndex = text.indexOf("?");
    if (queryIndex >= 0) {
      queryText = text.slice(queryIndex + 1);
      text = text.slice(0, queryIndex);
    }
    this.protocol = undefined;
    const proto = /^([a-zA-Z][a-zA-Z0-9+.-]*):\/\//.exec(text);
    if (proto) {
      this.protocol = proto[1];
      text = text.slice(proto[0].length);
    }
    this.auth = undefined;
    const slash = text.indexOf("/");
    let authority = slash < 0 ? text : text.slice(0, slash);
    const pathText = slash < 0 ? "" : text.slice(slash + 1);
    const at = authority.lastIndexOf("@");
    if (at >= 0) {
      const [user, password] = authority.slice(0, at).split(":");
      this.auth = { user, password };
      authority = authority.slice(at + 1);
    }
    this.port = undefined;
    const port = /:(\d+|\{\{[^}]+\}\})$/.exec(authority);
    if (port) {
      this.port = port[1];
      authority = authority.slice(0, port.index);
    }
    this.host = authority ? authority.split(".") : [];
    this.path = slash < 0 ? [] : pathText.split("/");
    this.query = new QueryParamList(parseQuery(queryText));
    this.variables = new PropertyList([]);
  }
  getHost() {
    return (this.host || []).join(".");
  }
  getRemote(forcePort) {
    const host = this.getHost();
    return this.port || forcePort
      ? `${host}:${this.port || (this.protocol === "https" ? 443 : 80)}`
      : host;
  }
  getPath(unresolved) {
    const path = `/${(this.path || []).join("/")}`;
    if (unresolved) return path;
    const vars = this.variables;
    return path.replace(/\/:([A-Za-z0-9_-]+)/g, (m, name) => {
      const v = vars && vars.get(name);
      return v === undefined ? m : `/${v}`;
    });
  }
  getQueryString() {
    return this.query.toString();
  }
  getPathWithQuery() {
    const query = this.getQueryString();
    return query ? `${this.getPath()}?${query}` : this.getPath();
  }
  getRaw() {
    return this.toString();
  }
  addQueryParams(params) {
    const list = typeof params === "string" ? parseQuery(params) : params;
    for (const p of list) this.query.add(p);
  }
  removeQueryParams(params) {
    const names = [].concat(params).map((p) => (isObject(p) ? p.key : p));
    for (const name of names) this.query.remove(name);
  }
  toString(forceProtocol) {
    let out = "";
    if (this.protocol) out += `${this.protocol}://`;
    else if (forceProtocol) out += "http://";
    if (this.auth && this.auth.user !== undefined) {
      out +=
        this.auth.password !== undefined
          ? `${this.auth.user}:${this.auth.password}@`
          : `${this.auth.user}@`;
    }
    out += this.getHost();
    if (this.port) out += `:${this.port}`;
    if (this.path && this.path.length) out += `/${this.path.join("/")}`;
    const query = this.getQueryString();
    if (query) out += `?${query}`;
    if (this.hash !== undefined) out += `#${this.hash}`;
    return out;
  }
  toJSON() {
    return {
      protocol: this.protocol,
      port: this.port,
      path: this.path,
      host: this.host,
      hash: this.hash,
      auth: this.auth,
      query: this.query.toJSON(),
      variable: this.variables.toJSON(),
    };
  }
  static parse(text) {
    return new Url(text).toJSON();
  }
}

// ---------------------------------------------------------------- SDK : body, requête, réponse

class RequestBody {
  constructor(value) {
    this.update(value);
  }
  update(value) {
    const body = value || {};
    this.mode = body.mode;
    this.raw = body.raw;
    this.urlencoded = new PropertyList(body.urlencoded || []);
    this.formdata = new PropertyList(body.formdata || []);
    this.graphql = body.graphql;
    this.file = body.file;
    this.options = body.options;
    this.disabled = body.disabled;
  }
  isEmpty() {
    switch (this.mode) {
      case "raw":
        return !this.raw;
      case "urlencoded":
        return this.urlencoded.count() === 0;
      case "formdata":
        return this.formdata.count() === 0;
      case "graphql":
        return !this.graphql;
      default:
        return true;
    }
  }
  toString() {
    switch (this.mode) {
      case "raw":
        return this.raw === undefined ? "" : String(this.raw);
      case "urlencoded":
        return this.urlencoded.members
          .filter((m) => !m.disabled)
          .map((m) => `${encodeURIComponent(m.key)}=${encodeURIComponent(m.value)}`)
          .join("&");
      case "graphql":
        return stringify(this.graphql);
      default:
        return "";
    }
  }
  toJSON() {
    const out = { mode: this.mode };
    if (this.mode === "raw") out.raw = this.raw;
    if (this.mode === "urlencoded") out.urlencoded = this.urlencoded.toJSON();
    if (this.mode === "formdata") out.formdata = this.formdata.toJSON();
    if (this.mode === "graphql") out.graphql = this.graphql;
    if (this.options) out.options = this.options;
    return out;
  }
}

function headerItems(header) {
  if (!header) return [];
  if (header instanceof PropertyList) return header.members.map((m) => ({ ...m }));
  if (Array.isArray(header)) return header;
  if (typeof header === "string") {
    return header
      .split(/\r?\n/)
      .filter(Boolean)
      .map((line) => {
        const i = line.indexOf(":");
        return { key: line.slice(0, i).trim(), value: line.slice(i + 1).trim() };
      });
  }
  return Object.keys(header).map((key) => ({ key, value: header[key] }));
}

class Request {
  constructor(options) {
    const value = typeof options === "string" ? { url: options } : options || {};
    this.id = value.id;
    this.name = value.name;
    this.url = value.url instanceof Url ? value.url : new Url(value.url);
    this.method = String(value.method || "GET").toUpperCase();
    this.headers = new HeaderList(headerItems(value.header || value.headers));
    this.body = value.body ? new RequestBody(value.body) : undefined;
    this.auth = value.auth;
    this.description = value.description;
  }
  getHeaders(options) {
    const out = {};
    for (const m of this.headers.members) {
      if (options && options.enabled && m.disabled) continue;
      const key = options && options.ignoreCase ? String(m.key).toLowerCase() : m.key;
      out[key] = m.value;
    }
    return out;
  }
  addHeader(header) {
    this.headers.add(header);
  }
  upsertHeader(header) {
    this.headers.upsert(header);
  }
  removeHeader(name) {
    this.headers.remove(isObject(name) ? name.key : name);
  }
  addQueryParams(params) {
    this.url.addQueryParams(params);
  }
  removeQueryParams(params) {
    this.url.removeQueryParams(params);
  }
  authorizeUsing(type, options) {
    this.auth = { type, [type]: options };
  }
  toJSON() {
    const out = {
      url: this.url.toString(),
      method: String(this.method).toUpperCase(),
      header: this.headers.toJSON(),
    };
    if (this.body) out.body = this.body.toJSON();
    if (this.auth) out.auth = this.auth;
    return out;
  }
  clone() {
    return new Request(this.toJSON());
  }
}

class Cookie {
  constructor(value) {
    Object.assign(this, value);
  }
  valueOf() {
    return this.value;
  }
  toString() {
    return `${this.name}=${this.value}`;
  }
}

class CookieList {
  constructor(items) {
    this.members = (items || []).map((c) => new Cookie(c));
  }
  one(name) {
    for (let i = this.members.length - 1; i >= 0; i--)
      if (this.members[i].name === name) return this.members[i];
    return undefined;
  }
  get(name) {
    const cookie = this.one(name);
    return cookie ? cookie.value : undefined;
  }
  has(name) {
    return this.one(name) !== undefined;
  }
  all() {
    return this.members.slice();
  }
  count() {
    return this.members.length;
  }
  each(fn) {
    this.members.forEach(fn);
  }
  filter(fn) {
    return this.members.filter(fn);
  }
  find(fn) {
    return this.members.find(fn);
  }
  map(fn) {
    return this.members.map(fn);
  }
  toObject() {
    const out = {};
    for (const c of this.members) out[c.name] = c.value;
    return out;
  }
  jar() {
    return cookieJar;
  }
}

// Cookies de la collection (`pm.cookies.jar()`). L'hôte répond aussitôt ; le
// rappel part ensuite, comme dans Postman.
function jarCall(call, callback, pick) {
  const { value, error } = JSON.parse(host.cookies(JSON.stringify(call)));
  if (!isFunction(callback)) return;
  setTimeout(() => (error ? callback(new Error(error)) : callback(null, pick(value))));
}

function jarArguments(method, url, callback) {
  const text = url ? pm.variables.replaceIn(String(url)) : "";
  if (!text) throw new TypeError(`CookieJar.${method}() requires a valid url`);
  if (callback !== undefined && !isFunction(callback))
    throw new TypeError(`CookieJar.${method}() requires a callback function`);
  return /^[a-z][a-z0-9+.-]*:\/\//i.test(text) ? text : `http://${text}`;
}

const cookieJar = {
  get(url, name, callback) {
    const target = jarArguments("get", url, callback || null);
    if (typeof name !== "string")
      throw new TypeError("CookieJar.get() requires cookie name to be a string");
    jarCall({ op: "list", url: target }, callback, (cookies) => {
      const cookie = cookies.find((c) => c.name === name);
      return cookie ? cookie.value : null;
    });
  },
  getAll(url, options, callback) {
    const done = isFunction(options) && !callback ? options : callback;
    const target = jarArguments("getAll", url, done || null);
    const http = !isObject(options) || options.http !== false;
    jarCall({ op: "list", url: target }, done, (cookies) => {
      return new CookieList(cookies.filter((c) => http || !c.httpOnly));
    });
  },
  set(url, name, value, callback) {
    const done = isFunction(value) && !callback ? value : callback;
    const target = jarArguments("set", url, done);
    const cookie = isObject(name) ? name : { name, value };
    let header = name;
    if (isObject(name) || (typeof value !== "function" && value !== undefined && value !== null)) {
      const parts = [`${cookie.name || cookie.key}=${cookie.value}`];
      if (cookie.domain) parts.push(`Domain=${cookie.domain}`);
      if (cookie.path) parts.push(`Path=${cookie.path}`);
      if (cookie.expires) parts.push(`Expires=${new Date(cookie.expires).toUTCString()}`);
      if (cookie.maxAge !== undefined) parts.push(`Max-Age=${cookie.maxAge}`);
      if (cookie.secure) parts.push("Secure");
      if (cookie.httpOnly) parts.push("HttpOnly");
      if (parts.some((part) => /[;\r\n]/.test(part)))
        throw new TypeError("CookieJar.set() requires a valid set cookie arguments");
      header = parts.join("; ");
    } else if (typeof name !== "string" || !name) {
      throw new TypeError("CookieJar.set() requires a valid set cookie arguments");
    }
    jarCall({ op: "set", url: target, header }, done, () => new Cookie(parseSetCookie(header)));
  },
  unset(url, name, callback) {
    const target = jarArguments("unset", url, callback);
    if (typeof name !== "string")
      throw new TypeError("CookieJar.unset() requires cookie name to be a string");
    jarCall({ op: "unset", url: target, name }, callback, () => undefined);
  },
  clear(url, callback) {
    jarCall({ op: "unset", url: jarArguments("clear", url, callback) }, callback, () => undefined);
  },
};

function parseSetCookie(header) {
  const parts = String(header).split(";");
  const [nameValue, ...attrs] = parts;
  const i = nameValue.indexOf("=");
  const cookie = { name: nameValue.slice(0, i).trim(), value: nameValue.slice(i + 1).trim() };
  for (const attr of attrs) {
    const j = attr.indexOf("=");
    const key = (j < 0 ? attr : attr.slice(0, j)).trim().toLowerCase();
    const value = j < 0 ? true : attr.slice(j + 1).trim();
    if (key === "domain") cookie.domain = value;
    else if (key === "path") cookie.path = value;
    else if (key === "expires") cookie.expires = value;
    else if (key === "max-age") cookie.maxAge = Number(value);
    else if (key === "secure") cookie.secure = true;
    else if (key === "httponly") cookie.httpOnly = true;
    else if (key === "samesite") cookie.sameSite = value;
  }
  return cookie;
}

const reasons = {
  200: "OK",
  201: "Created",
  202: "Accepted",
  204: "No Content",
  301: "Moved Permanently",
  302: "Found",
  304: "Not Modified",
  307: "Temporary Redirect",
  308: "Permanent Redirect",
  400: "Bad Request",
  401: "Unauthorized",
  403: "Forbidden",
  404: "Not Found",
  405: "Method Not Allowed",
  406: "Not Acceptable",
  409: "Conflict",
  415: "Unsupported Media Type",
  422: "Unprocessable Entity",
  429: "Too Many Requests",
  500: "Internal Server Error",
  502: "Bad Gateway",
  503: "Service Unavailable",
  504: "Gateway Timeout",
};

class Response {
  constructor(value) {
    const r = value || {};
    this.code = r.code;
    this.status = r.status || reasons[r.code] || "";
    this.headers = new HeaderList((r.headers || []).map(([key, value]) => ({ key, value })));
    this.responseTime = r.responseTime;
    this.responseSize = r.responseSize !== undefined ? r.responseSize : (r.body || "").length;
    this._body = r.body === undefined ? "" : r.body;
    this._base64 = r.bodyBase64;
    this.cookies = new CookieList(
      (r.headers || [])
        .filter(([k]) => k.toLowerCase() === "set-cookie")
        .map(([, v]) => parseSetCookie(v)),
    );
    Object.defineProperty(this, "to", {
      get: () => library("chai").expect(this).to,
      enumerable: false,
    });
    Object.defineProperty(this, "stream", {
      get: () =>
        globalThis.Buffer.from(
          this._base64 !== undefined ? this._base64 : this._body,
          this._base64 !== undefined ? "base64" : "utf8",
        ),
      enumerable: false,
    });
  }
  text() {
    return this._body;
  }
  json(reviver) {
    const text = this._body.charCodeAt(0) === 0xfeff ? this._body.slice(1) : this._body;
    return JSON.parse(text, reviver);
  }
  reason() {
    return this.status;
  }
  dataURI() {
    return this._sdk().dataURI();
  }
  size() {
    return {
      body: this.responseSize,
      header: this.headers.toString().length,
      total: this.responseSize,
    };
  }
  contentInfo() {
    return this._sdk().contentInfo();
  }
  // Même réponse pour `postman-collection`, qui sait reconnaître son contenu.
  _sdk() {
    const sdk = library("postman-collection");
    return new sdk.Response({
      code: this.code,
      status: this.status,
      header: this.headers.toJSON(),
      stream: this.stream,
      responseTime: this.responseTime,
    });
  }
  toJSON() {
    return {
      code: this.code,
      status: this.status,
      header: this.headers.toJSON(),
      body: this._body,
      responseTime: this.responseTime,
    };
  }
}

// ---------------------------------------------------------------- variables

const scopes = ["local", "data", "environment", "collection", "global"];

class VariableScope {
  constructor(name, values, readOnly) {
    this._scope = name;
    this._values = new Map();
    this._readOnly = Boolean(readOnly);
    for (const [key, value] of values || []) this._values.set(key, value);
  }
  get(key) {
    return this._values.get(String(key));
  }
  set(key, value) {
    if (this._readOnly) throw new Error(`${this._scope} variables are read-only`);
    const name = String(key);
    this._values.set(name, value);
    if (this._scope !== "local")
      state.changes.push({ scope: this._scope, name, value: persisted(value) });
  }
  unset(key) {
    const name = String(key);
    if (!this._values.has(name)) return;
    this._values.delete(name);
    if (this._scope !== "local") state.changes.push({ scope: this._scope, name, value: null });
  }
  has(key) {
    return this._values.has(String(key));
  }
  clear() {
    for (const name of this._values.keys()) this.unset(name);
  }
  toObject() {
    const out = {};
    for (const [k, v] of this._values) out[k] = v;
    return out;
  }
  toJSON() {
    return { values: [...this._values].map(([key, value]) => ({ type: "any", value, key })) };
  }
  replaceIn(template) {
    return replaceIn(template, (name) =>
      this._values.has(name) ? this._values.get(name) : undefined,
    );
  }
  get values() {
    return new PropertyList([...this._values].map(([key, value]) => ({ key, value })));
  }
}

function uuidV4() {
  const hex = "0123456789abcdef";
  let out = "";
  for (let i = 0; i < 36; i++) {
    if (i === 8 || i === 13 || i === 18 || i === 23) out += "-";
    else if (i === 14) out += "4";
    else if (i === 19) out += hex[8 + Math.floor(Math.random() * 4)];
    else out += hex[Math.floor(Math.random() * 16)];
  }
  return out;
}

function replaceIn(template, lookup, depth) {
  if (typeof template !== "string") {
    if (isObject(template)) return JSON.parse(replaceIn(JSON.stringify(template), lookup, depth));
    return template;
  }
  const level = depth || 0;
  return template.replace(/\{\{([^{}]+)\}\}/g, (match, rawName) => {
    const name = rawName.trim();
    if (name.startsWith("$")) {
      const generated = host.dynamic(name);
      if (generated !== undefined && generated !== null) return generated;
    }
    const value = lookup(name);
    if (value === undefined) return match;
    const text = persisted(value);
    return level < 10 ? replaceIn(text, lookup, level + 1) : text;
  });
}

class Variables {
  constructor(all) {
    this._all = all;
  }
  _lookup(name) {
    for (const scope of scopes) {
      const s = this._all[scope];
      if (s.has(name)) return s.get(name);
    }
    return undefined;
  }
  get(key) {
    return this._lookup(String(key));
  }
  set(key, value) {
    this._all.local.set(key, value);
  }
  unset(key) {
    this._all.local.unset(key);
  }
  has(key) {
    return scopes.some((scope) => this._all[scope].has(String(key)));
  }
  toObject() {
    const out = {};
    for (const scope of [...scopes].reverse()) Object.assign(out, this._all[scope].toObject());
    return out;
  }
  replaceIn(template) {
    return replaceIn(template, (name) => this._lookup(name));
  }
}

// ---------------------------------------------------------------- tests

function recordTest(name, outcome) {
  state.tests.push({ name: String(name), ...outcome });
}

function failure(error) {
  const at = where(error);
  const out = { passed: false, error: message(error) };
  if (at.line !== undefined) out.line = at.line;
  return out;
}

function runTest(name, fn) {
  if (typeof fn !== "function") {
    recordTest(name, { passed: false, error: "test function missing" });
    return;
  }
  if (fn.length >= 1) {
    // Test asynchrone avec `done`.
    state.pendingTests++;
    let finished = false;
    const done = (error) => {
      if (finished) return;
      finished = true;
      state.pendingTests--;
      recordTest(name, error ? failure(error) : { passed: true });
    };
    try {
      fn(done);
    } catch (error) {
      done(error);
    }
    return;
  }
  try {
    const result = fn();
    if (result && typeof result.then === "function") {
      state.pendingTests++;
      result.then(
        () => {
          state.pendingTests--;
          recordTest(name, { passed: true });
        },
        (error) => {
          state.pendingTests--;
          recordTest(name, failure(error));
        },
      );
      return;
    }
    recordTest(name, { passed: true });
  } catch (error) {
    recordTest(name, failure(error));
  }
}

function test(name, fn) {
  runTest(name, fn);
  return pm;
}
test.skip = (name) => {
  recordTest(name, { passed: true, skipped: true });
  return pm;
};
test.index = () => state.tests.length;

// ---------------------------------------------------------------- console

function makeConsole() {
  const log =
    (level) =>
    (...args) => {
      state.logs.push({ level, message: args.map(stringify).join(" ") });
    };
  return {
    log: log("log"),
    info: log("info"),
    warn: log("warn"),
    error: log("error"),
    debug: log("debug"),
    trace: log("debug"),
    clear: () => {},
  };
}

// ---------------------------------------------------------------- minuteries

let timerId = 0;
let clock = 0;
const timers = new Map();

function addTimer(fn, ms, args, repeat) {
  const id = ++timerId;
  const delay = Math.max(0, Number(ms) || 0);
  timers.set(id, { fn, args, at: clock + delay, delay, repeat });
  return id;
}

function setTimeout(fn, ms, ...args) {
  return addTimer(fn, ms, args, false);
}
function setInterval(fn, ms, ...args) {
  return addTimer(fn, ms, args, true);
}
function setImmediate(fn, ...args) {
  return addTimer(fn, 0, args, false);
}
function clearTimeout(id) {
  timers.delete(id);
}

// Exécute la prochaine minuterie (en attendant son échéance) ; faux s'il n'y en a plus.
function nextTimer() {
  if (timers.size === 0) return false;
  let next = null;
  for (const [id, timer] of timers) {
    if (!next || timer.at < next[1].at || (timer.at === next[1].at && id < next[0]))
      next = [id, timer];
  }
  const [id, timer] = next;
  if (timer.at > clock) {
    host.sleep(timer.at - clock);
    clock = timer.at;
  }
  if (timer.repeat) timer.at = clock + Math.max(1, timer.delay);
  else timers.delete(id);
  try {
    if (typeof timer.fn === "function") timer.fn(...timer.args);
  } catch (error) {
    scriptError(error);
  }
  return true;
}

// ---------------------------------------------------------------- envoi

function requestPayload(req) {
  const request =
    req instanceof Request
      ? req
      : new Request(isObject(req) && isFunction(req.toJSON) ? req.toJSON() : req);
  const body = request.body;
  const payload = {
    method: request.method,
    url: pm.variables.replaceIn(request.url.toString()),
    headers: request.headers.members
      .filter((m) => !m.disabled)
      .map((m) => [m.key, pm.variables.replaceIn(String(m.value))]),
  };
  if (body && body.mode) {
    if (body.mode === "raw")
      payload.body = pm.variables.replaceIn(body.raw === undefined ? "" : String(body.raw));
    else if (body.mode === "urlencoded") {
      payload.body = body.urlencoded.members
        .filter((m) => !m.disabled)
        .map(
          (m) =>
            `${encodeURIComponent(m.key)}=${encodeURIComponent(pm.variables.replaceIn(String(m.value)))}`,
        )
        .join("&");
      if (!request.headers.has("content-type"))
        payload.headers.push(["Content-Type", "application/x-www-form-urlencoded"]);
    } else if (body.mode === "formdata") {
      payload.form = body.formdata.members
        .filter((m) => !m.disabled && m.type !== "file")
        .map((m) => [m.key, pm.variables.replaceIn(String(m.value))]);
    } else if (body.mode === "graphql") {
      payload.body = JSON.stringify(body.graphql);
      if (!request.headers.has("content-type"))
        payload.headers.push(["Content-Type", "application/json"]);
    }
  }
  return payload;
}

function sendRequest(req, callback) {
  let outcome;
  try {
    const payload = requestPayload(req);
    const raw = JSON.parse(host.send(JSON.stringify(payload)));
    state.sent.push({ method: payload.method, url: payload.url, code: raw.code, error: raw.error });
    outcome = raw.error ? { error: new Error(raw.error) } : { response: new Response(raw) };
  } catch (error) {
    outcome = { error };
  }
  if (typeof callback === "function") {
    setTimeout(() => callback(outcome.error || null, outcome.error ? undefined : outcome.response));
    return undefined;
  }
  return outcome.error ? Promise.reject(outcome.error) : Promise.resolve(outcome.response);
}

// ---------------------------------------------------------------- objet pm

let pm;

function scriptError(error) {
  const at = where(error);
  state.errors.push({
    message: message(error),
    ...at,
    source: at.source !== undefined ? at.source : state.source,
  });
}

function makeExecution(context) {
  const location = (context.info && context.info.location) || [];
  location.current = context.info && context.info.eventName;
  return {
    setNextRequest(name) {
      state.nextRequest = name === undefined ? null : name;
    },
    skipRequest() {
      if (context.info && context.info.eventName === "prerequest") state.skip = true;
    },
    location,
  };
}

function buildPm(context) {
  const values = context.variables || {};
  const all = {
    local: new VariableScope("local", values.local),
    data: new VariableScope("data", values.data),
    environment: new VariableScope("environment", values.environment),
    collection: new VariableScope("collection", values.collection),
    global: new VariableScope("global", values.global),
  };
  all.environment.name = context.environmentName;
  const request = new Request(context.request || {});
  const response = context.response ? new Response(context.response) : undefined;
  const info = context.info || {};
  const out = {
    info: {
      eventName: info.eventName,
      iteration: info.iteration || 0,
      iterationCount: info.iterationCount || 1,
      requestName: info.requestName,
      requestId: info.requestId,
    },
    variables: new Variables(all),
    environment: all.environment,
    collectionVariables: all.collection,
    globals: all.global,
    iterationData: all.data,
    request,
    response,
    cookies: new CookieList(context.cookies || []),
    test,
    sendRequest,
    execution: makeExecution(context),
    require: requireLocal,
    vault: {
      get: () => Promise.reject(new Error("pm.vault is not supported")),
      set: () => Promise.reject(new Error("pm.vault is not supported")),
      unset: () => Promise.reject(new Error("pm.vault is not supported")),
    },
    visualizer: {
      set(template, data) {
        if (typeof template !== "string") {
          throw new TypeError("pm.visualizer.set: template must be a string");
        }
        let plain = data === undefined || data === null ? {} : data;
        try {
          plain = JSON.parse(JSON.stringify(plain));
        } catch {
          plain = {};
        }
        state.visualizer = { template, data: plain };
      },
      clear() {
        state.visualizer = null;
      },
    },
    _all: all,
  };
  Object.defineProperty(out, "expect", { get: () => library("chai").expect, enumerable: true });
  return out;
}

// ---------------------------------------------------------------- API héritée (postman.*, tests[], …)

function installLegacy(context) {
  const all = pm._all;
  const tests = {};
  globalThis.tests = tests;
  globalThis.postman = {
    setEnvironmentVariable: (k, v) => all.environment.set(k, v),
    getEnvironmentVariable: (k) => all.environment.get(k),
    clearEnvironmentVariable: (k) => all.environment.unset(k),
    clearEnvironmentVariables: () => all.environment.clear(),
    setGlobalVariable: (k, v) => all.global.set(k, v),
    getGlobalVariable: (k) => all.global.get(k),
    clearGlobalVariable: (k) => all.global.unset(k),
    clearGlobalVariables: () => all.global.clear(),
    getVariable: (k) => pm.variables.get(k),
    setNextRequest: (name) => pm.execution.setNextRequest(name),
    getResponseHeader: (name) => (pm.response ? pm.response.headers.get(name) : undefined),
    getResponseCookie: (name) => (pm.response ? pm.response.cookies.one(name) : undefined),
  };
  globalThis.environment = all.environment.toObject();
  globalThis.globals = all.global.toObject();
  globalThis.data = all.data.toObject();
  globalThis.iteration = pm.info.iteration;
  globalThis.request = {
    url: pm.request.url.toString(),
    method: pm.request.method,
    headers: pm.request.getHeaders({ enabled: true, ignoreCase: true }),
    data: pm.request.body
      ? pm.request.body.mode === "raw"
        ? pm.request.body.raw
        : pm.request.body.urlencoded.toObject(true)
      : {},
    name: pm.info.requestName,
    id: pm.info.requestId,
  };
  if (pm.response) {
    const r = pm.response;
    globalThis.responseBody = r.text();
    globalThis.responseCode = { code: r.code, name: r.status, detail: r.status };
    globalThis.responseHeaders = r.headers.toObject(true, true);
    globalThis.responseTime = r.responseTime;
    globalThis.responseCookies = r.cookies.all();
  }
  globalThis.xml2Json = (text) => {
    let out;
    library("xml2js").parseString(text, { explicitArray: false, async: false }, (err, result) => {
      if (err) throw err;
      out = result;
    });
    return out;
  };
  void context;
  return tests;
}

// ---------------------------------------------------------------- dialectes

function installDialect(dialect) {
  const all = pm._all;
  if (dialect === "insomnia") {
    globalThis.insomnia = pm;
    return;
  }
  if (dialect === "bru") {
    const chai = () => library("chai");
    globalThis.bru = {
      getEnvVar: (k) => all.environment.get(k),
      setEnvVar: (k, v) => all.environment.set(k, v),
      deleteEnvVar: (k) => all.environment.unset(k),
      hasEnvVar: (k) => all.environment.has(k),
      getGlobalEnvVar: (k) => all.global.get(k),
      setGlobalEnvVar: (k, v) => all.global.set(k, v),
      getCollectionVar: (k) => all.collection.get(k),
      getVar: (k) => all.local.get(k),
      setVar: (k, v) => all.local.set(k, v),
      deleteVar: (k) => all.local.unset(k),
      hasVar: (k) => all.local.has(k),
      getRequestVar: (k) => pm.variables.get(k),
      getProcessEnv: () => undefined,
      getEnvName: () => all.environment.name,
      interpolate: (s) => pm.variables.replaceIn(s),
      setNextRequest: (name) => pm.execution.setNextRequest(name),
      runner: {
        skipRequest: () => pm.execution.skipRequest(),
        stopExecution: () => pm.execution.setNextRequest(null),
        setNextRequest: (n) => pm.execution.setNextRequest(n),
      },
      sleep: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
      sendRequest: (options, cb) => sendRequest(options, cb),
    };
    const r = pm.request;
    globalThis.req = {
      getUrl: () => r.url.toString(),
      setUrl: (u) => r.url.update(u),
      getMethod: () => r.method,
      setMethod: (m) => {
        r.method = String(m).toUpperCase();
      },
      getHeader: (n) => r.headers.get(n),
      getHeaders: () => r.getHeaders({ enabled: true }),
      setHeader: (n, v) => r.headers.upsert({ key: n, value: v }),
      setHeaders: (h) => {
        for (const k of Object.keys(h)) r.headers.upsert({ key: k, value: h[k] });
      },
      deleteHeader: (n) => r.headers.remove(n),
      getBody: () => {
        if (!r.body) return undefined;
        try {
          return JSON.parse(r.body.raw);
        } catch {
          return r.body.raw;
        }
      },
      setBody: (b) => {
        if (!r.body) r.body = new RequestBody({ mode: "raw" });
        r.body.mode = "raw";
        r.body.raw = typeof b === "string" ? b : JSON.stringify(b);
      },
      getName: () => pm.info.requestName,
    };
    if (pm.response) {
      const res = pm.response;
      let body;
      try {
        body = res.json();
      } catch {
        body = res.text();
      }
      globalThis.res = {
        status: res.code,
        statusText: res.status,
        headers: res.headers.toObject(true, false),
        body,
        responseTime: res.responseTime,
        getStatus: () => res.code,
        getStatusText: () => res.status,
        getHeader: (n) => res.headers.get(n),
        getHeaders: () => res.headers.toObject(true, false),
        getBody: () => body,
        getResponseTime: () => res.responseTime,
      };
    }
    globalThis.test = (name, fn) => runTest(name, fn);
    Object.defineProperty(globalThis, "expect", { get: () => chai().expect, configurable: true });
    Object.defineProperty(globalThis, "assert", { get: () => chai().assert, configurable: true });
    return;
  }
  if (dialect === "jetbrains") {
    const globalScope = {
      set: (k, v) => all.global.set(k, v),
      get: (k) => all.global.get(k),
      isEmpty: () => all.global._values.size === 0,
      clear: (k) => all.global.unset(k),
      clearAll: () => all.global.clear(),
    };
    globalThis.client = {
      global: globalScope,
      test: (name, fn) => runTest(name, fn),
      assert: (condition, msg) => {
        if (!condition) throw new Error(msg || "Assertion failed");
      },
      log: (...args) => state.logs.push({ level: "log", message: args.map(stringify).join(" ") }),
      exit: () => pm.execution.setNextRequest(null),
    };
    globalThis.request = {
      variables: { get: (k) => pm.variables.get(k), set: (k, v) => all.local.set(k, v) },
      environment: { get: (k) => all.environment.get(k) },
      url: {
        toString: () => pm.request.url.toString(),
        tryGetSubstituted: () => pm.variables.replaceIn(pm.request.url.toString()),
      },
      method: pm.request.method,
      headers: {
        findByName: (n) =>
          pm.request.headers.has(n) ? { name: n, value: () => pm.request.headers.get(n) } : null,
        all: () => pm.request.headers.members.map((m) => ({ name: m.key, value: () => m.value })),
      },
      body: { getRaw: () => (pm.request.body ? pm.request.body.raw : undefined) },
    };
    if (pm.response) {
      const res = pm.response;
      const [mimeType, ...params] = String(res.headers.get("content-type") || "").split(";");
      const charset = params.map((p) => /charset=(.+)/i.exec(p)).find(Boolean);
      let body;
      try {
        body = res.json();
      } catch {
        body = res.text();
      }
      globalThis.response = {
        status: res.code,
        body,
        headers: {
          valueOf: (n) => res.headers.get(n) || null,
          valuesOf: (n) =>
            res.headers.members
              .filter((m) => m.key.toLowerCase() === String(n).toLowerCase())
              .map((m) => m.value),
        },
        contentType: { mimeType: mimeType.trim(), charset: charset && charset[1].trim() },
      };
    }
  }
}

// ---------------------------------------------------------------- globaux du sandbox

function base64Encode(text) {
  return globalThis.Buffer.from(String(text), "binary").toString("base64");
}
function base64Decode(text) {
  return globalThis.Buffer.from(String(text), "base64").toString("binary");
}

function installGlobals() {
  const lazy = (name, get) => {
    let cached;
    Object.defineProperty(globalThis, name, {
      get: () => (cached === undefined ? (cached = get()) : cached),
      set: (v) => {
        cached = v;
      },
      configurable: true,
    });
  };
  globalThis.console = makeConsole();
  globalThis.setTimeout = setTimeout;
  globalThis.setInterval = setInterval;
  globalThis.setImmediate = setImmediate;
  globalThis.clearTimeout = clearTimeout;
  globalThis.clearInterval = clearTimeout;
  globalThis.clearImmediate = clearTimeout;
  globalThis.require = requireModule;
  globalThis.process = globalThis.process || {
    env: {},
    nextTick: (fn, ...a) => Promise.resolve().then(() => fn(...a)),
    version: "v20.0.0",
    versions: {},
    platform: "uf",
    browser: true,
    cwd: () => "/",
  };
  lazy("Buffer", () => library("buffer").Buffer);
  lazy("_", () => library("lodash"));
  lazy("CryptoJS", () => library("crypto-js"));
  lazy("tv4", () => library("tv4"));
  lazy("cheerio", () => library("cheerio"));
  lazy("chai", () => library("chai"));
  lazy("moment", () => library("moment"));
  // Aléa non cryptographique (QuickJS n'a pas de source système) : uuid, crypto-js.
  globalThis.crypto = {
    getRandomValues(array) {
      for (let i = 0; i < array.length; i++)
        array[i] = Math.floor(Math.random() * 256 ** (array.BYTES_PER_ELEMENT || 1));
      return array;
    },
    randomUUID: uuidV4,
  };
  globalThis.atob = base64Decode;
  globalThis.btoa = base64Encode;
  globalThis.uf = {
    output(name, value) {
      state.outputs.push({ name: String(name), value: persisted(value) });
    },
    steps: (state.context && state.context.steps) || {},
    rt: state.context && state.context.realtime ? realtime(state.context.realtime) : undefined,
    grpc:
      state.context && state.context.realtime && state.context.realtime.grpc
        ? grpcCall(state.context.realtime)
        : undefined,
    // Réponse GraphQL ; `operation` : position dans un lot.
    graphql: {
      data(path, operation = 0) {
        const data = graphqlAnswer(operation).data;
        const steps = path === undefined ? [] : String(path).split(/[.[\]]+/);
        return steps
          .filter(Boolean)
          .reduce((value, step) => (value == null ? undefined : value[step]), data);
      },
      errors: (operation = 0) => graphqlAnswer(operation).errors || [],
    },
    // XPath 1.0 : les préfixes de la réponse valent aussi dans l'expression.
    xml: {
      xpath: (path, namespaces, text) => readXml("xpath", text, { path: String(path), namespaces }),
    },
    soap: {
      fault: (text) => readXml("fault", text),
      body: (text) => readXml("body", text),
    },
  };
}

function readXml(op, given, more) {
  const { response } = globalThis.pm;
  if (given === undefined && !response) throw new Error("uf.xml needs a response");
  const contentType = given === undefined ? response.headers.get("Content-Type") : undefined;
  const text = given === undefined ? response.text() : String(given);
  const answer = JSON.parse(host.xml(JSON.stringify({ op, text, contentType, ...more })));
  if (answer.error) throw new Error(answer.error);
  return answer.value;
}

function graphqlAnswer(operation) {
  if (!globalThis.pm.response) throw new Error("uf.graphql needs a response");
  const body = globalThis.pm.response.json();
  return (Array.isArray(body) ? body[operation] : body) || {};
}

// ---------------------------------------------------------------- uf.rt (session temps réel)

function callSession(payload) {
  const answer = JSON.parse(host.realtime(JSON.stringify(payload)));
  if (answer.error) throw new Error(answer.error);
  return answer.value;
}

// Appel gRPC : messages en JSON, statut `{ code, name, message, details }` à la fin.
function grpcCall(context) {
  const { send, message, close } = realtime(context);
  return {
    message: message && message.kind === "text" ? message.json() : undefined,
    send: (data) => send(data),
    end: () => Promise.resolve(callSession({ op: "end" })),
    cancel: () => close(),
    status: () => callSession({ op: "status" }) || undefined,
  };
}

function realtime(context) {
  const call = callSession;
  // L'hôte répond de façon bloquante ; l'API reste en promesses.
  const later = (run) => {
    try {
      return Promise.resolve(run());
    } catch (error) {
      return Promise.reject(error);
    }
  };
  const text = (data) => (typeof data === "string" ? data : JSON.stringify(data));
  const view = (raw) => raw && { ...raw, json: () => JSON.parse(raw.data) };
  const send = (data, options) =>
    call({ op: "send", data: text(data), binary: Boolean(options && options.binary) });
  const timeout = (options) => (options && options.timeoutMs) || 5000;
  return {
    message: view(context.message) || undefined,
    send: (data, options) => later(() => send(data, options)),
    emit: (event, ...args) =>
      later(() => {
        const seq = call({ op: "emit", event: String(event), args, ack: true });
        const ack = call({ op: "reply", seq });
        return ack.args && ack.args.length === 1 ? ack.args[0] : ack.args;
      }),
    // MQTT : `options` porte `qos`, `retain` et `properties`.
    publish: (topic, data, options) =>
      later(() =>
        call({
          op: "publish",
          value: {
            ...options,
            topic: String(topic),
            payload: text(data === undefined ? "" : data),
          },
        }),
      ),
    close: (code, reason) =>
      later(() => call({ op: "close", code, reason: reason && text(reason) })),
    expect: (predicate, options) =>
      later(() => {
        const until = Date.now() + timeout(options);
        for (let after; ;) {
          const timeoutMs = Math.max(until - Date.now(), 0);
          const found = view(call({ op: "next", after, timeoutMs }));
          if (predicate(found)) return found;
          after = found.seq;
        }
      }),
    expectReply: (data, options) =>
      later(() => view(call({ op: "reply", seq: send(data), timeoutMs: timeout(options) }))),
  };
}

// ---------------------------------------------------------------- cycle de l'exécution

let legacyTests = {};

globalThis.__uf = {
  start(json) {
    const context = JSON.parse(json);
    state.context = context;
    installGlobals();
    pm = buildPm(context);
    globalThis.pm = pm;
    legacyTests = installLegacy(context);
    installDialect(context.dialect || "pm");
  },
  run(index, fn) {
    state.source = index;
    let result;
    try {
      result = fn();
    } catch (error) {
      scriptError(error);
      return;
    }
    if (result && typeof result.then === "function") {
      result.then(undefined, (error) => scriptError(error));
    }
  },
  // Fait avancer les minuteries ; faux quand il ne reste rien à exécuter.
  tick() {
    return nextTimer();
  },
  finish() {
    for (const name of Object.keys(legacyTests)) {
      recordTest(
        name,
        legacyTests[name] ? { passed: true } : { passed: false, error: "test failed" },
      );
    }
    const out = {
      tests: state.tests,
      logs: state.logs,
      changes: state.changes,
      outputs: state.outputs,
      sent: state.sent,
      errors: state.errors,
      skip: state.skip,
      pendingTests: state.pendingTests,
      locals: [...pm._all.local._values].map(([k, v]) => [k, persisted(v)]),
    };
    if (state.visualizer) out.visualizer = state.visualizer;
    if (state.nextRequest !== undefined) out.nextRequest = state.nextRequest;
    if (state.context && state.context.info && state.context.info.eventName === "prerequest") {
      out.request = pm.request.toJSON();
    }
    return JSON.stringify(out);
  },
};
