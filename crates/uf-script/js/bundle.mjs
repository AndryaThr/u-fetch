// Regroupe chaque bibliothèque du sandbox (plan 26) en un fichier CommonJS
// autonome dans dist/<nom>.js, chargé par uf-script au premier `require`.
// Lancé par `cargo xtask gen` ; les fichiers produits sont commités.
import { build } from "esbuild";
import { mkdir, readFile, writeFile } from "node:fs/promises";
import { createRequire } from "node:module";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));
const require = createRequire(import.meta.url);
const out = join(here, "dist");

// Nom exposé à `require(...)` → expression d'entrée.
const libraries = {
  chai: "require('chai')",
  lodash: "require('lodash')",
  moment: "require('moment')",
  "crypto-js": "require('crypto-js')",
  ajv: "require('ajv')",
  tv4: "require('tv4')",
  xml2js: "require('xml2js')",
  cheerio: "require('cheerio')",
  "csv-parse/lib/sync": "require('csv-parse/sync').parse",
  uuid: "require('uuid')",
  buffer: "require('buffer')",
  url: "require('url')",
  querystring: "require('querystring-es3')",
  events: "require('events')",
  string_decoder: "require('string_decoder')",
  "postman-collection": "require('postman-collection')",
  assert: "require('assert/')",
  util: "require('util/')",
  path: "require('path-browserify')",
  punycode: "require('punycode/')",
  stream: "require('stream-browserify')",
};

// Modules Node remplacés par leurs équivalents navigateur ; les autres sont vides.
const builtins = {
  buffer: require.resolve("buffer/"),
  events: require.resolve("events/"),
  string_decoder: require.resolve("string_decoder/"),
  querystring: require.resolve("querystring-es3"),
  url: require.resolve("url/"),
  punycode: require.resolve("punycode/"),
};
// Utiles seulement aux bibliothèques qui en dépendent vraiment.
const full = {
  assert: ["util"],
  "postman-collection": ["path"],
};
const optional = { util: require.resolve("util/"), path: require.resolve("path-browserify") };
const empty = ["stream", "timers", "util", "crypto", "fs", "path", "os", "http", "https", "zlib"];

const node = (library) => ({
  name: "node-builtins",
  setup(b) {
    b.onResolve({ filter: /^(node:)?[a-z_]+$/ }, (args) => {
      const name = args.path.replace(/^node:/, "");
      if (builtins[name] && args.importer && !args.importer.includes(`${name}`)) {
        return { path: builtins[name] };
      }
      if (full[library]?.includes(name)) return { path: optional[name] };
      if (empty.includes(name)) return { path: name, namespace: "empty" };
      return undefined;
    });
    b.onLoad({ filter: /.*/, namespace: "empty" }, () => ({ contents: "module.exports = {};" }));
  },
});

// `postman-collection` embarque les tables chinoises, japonaises et coréennes
// (400 Ko) : le texte des réponses est décodé par l'application, pas par lui.
const encodings = {
  name: "encodings",
  setup(b) {
    b.onLoad({ filter: /iconv-lite[\\/]encodings[\\/]dbcs-data\.js$/ }, () => ({
      contents: "module.exports = {};",
    }));
  },
};

// Les variables `$random*` viennent du générateur de l'application, pas de Faker.
// Leurs noms se lisent dans le source : le charger demanderait un vieux Faker.
const names = Array.from(
  (
    await readFile(require.resolve("postman-collection/lib/superstring/dynamic-variables"), "utf8")
  ).matchAll(/^ {8}(\$\w+): \{/gm),
  (match) => match[1],
);
if (names.length < 100) throw new Error(`variables dynamiques : ${names.length} noms lus`);
const dynamicVariables = {
  name: "dynamic-variables",
  setup(b) {
    b.onResolve({ filter: /\/dynamic-variables$/ }, () => ({
      path: "dynamic-variables",
      namespace: "dynamic-variables",
    }));
    b.onLoad({ filter: /.*/, namespace: "dynamic-variables" }, () => ({
      contents: `for (const name of ${JSON.stringify(names)})
        exports[name] = { generator: () => pm.variables.replaceIn("{{" + name + "}}") };`,
    }));
  },
};

// `domutils` 4 (imposé par `resolutions`, failles corrigées) ne réexporte plus ces
// fonctions de `domhandler`, que `css-select` 5 y cherche.
const domutils = {
  name: "domutils",
  setup(b) {
    b.onResolve({ filter: /^domutils$/ }, (args) =>
      args.namespace === "domutils" ? undefined : { path: "domutils", namespace: "domutils" },
    );
    b.onLoad({ filter: /.*/, namespace: "domutils" }, () => ({
      contents: `export * from "domutils";
        export { hasChildren, isCDATA, isComment, isDocument, isTag, isText } from "domhandler";`,
      resolveDir: here,
    }));
  },
};

await mkdir(out, { recursive: true });
for (const [name, entry] of Object.entries(libraries)) {
  const result = await build({
    stdin: { contents: `module.exports = ${entry};`, resolveDir: here },
    bundle: true,
    format: "cjs",
    platform: "browser",
    target: "es2020",
    minify: true,
    legalComments: "none",
    write: false,
    plugins: [node(name), dynamicVariables, encodings, domutils],
    define: { global: "globalThis", "process.env.NODE_ENV": '"production"' },
    logLevel: "error",
    // Certaines dépendances (sax récent) étendent des classes Web Streams que
    // QuickJS n'a pas ; elles ne servent pas aux usages synchrones.
    banner: { js: "var WritableStream = globalThis.WritableStream || class WritableStream {};" },
  });
  const file = join(out, `${name.replaceAll("/", "__")}.js`);
  await writeFile(file, result.outputFiles[0].text);
  console.log(`${name}: ${result.outputFiles[0].text.length} o`);
}
