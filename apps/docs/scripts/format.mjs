import { readFileSync } from "node:fs";
import { join } from "node:path";

/** Fichiers d'une collection : schéma, emplacement, exemple canonique (testé à l'octet près). */
const KINDS = [
  ["manifest", "ufetch.yaml", "ufetch.yaml"],
  ["folder", "collection/**/_folder.yaml", "collection/users/_folder.yaml"],
  ["request", "collection/**/*.req.yaml", "collection/users/create-user.req.yaml"],
  ["graphql", "collection/**/*.gql.yaml", "collection/products.gql.yaml"],
  ["soap", "collection/**/*.soap.yaml", "collection/soap/add.soap.yaml"],
  ["ws", "collection/**/*.ws.yaml", "collection/protocols/chat.ws.yaml"],
  ["sse", "collection/**/*.sse.yaml", "collection/protocols/notifications.sse.yaml"],
  ["sio", "collection/**/*.sio.yaml", "collection/protocols/jeu.sio.yaml"],
  ["grpc", "collection/**/*.grpc.yaml", "collection/protocols/get-order.grpc.yaml"],
  ["mqtt", "collection/**/*.mqtt.yaml", "collection/protocols/capteurs.mqtt.yaml"],
  ["mcp", "collection/**/*.mcp.yaml", "collection/protocols/serveur.mcp.yaml"],
  ["llm", "collection/**/*.llm.yaml", "collection/protocols/resume.llm.yaml"],
  ["example", "collection/**/*.examples/*.yaml", "collection/users/get-user.examples/200-ok.yaml"],
  [
    "snapshot",
    "collection/**/*.snapshots/*.yaml",
    "collection/users/get-user.snapshots/reference.yaml",
  ],
  ["environment", "environments/*.yaml", "environments/dev.yaml"],
  ["automation", "automations/*.auto.yaml", "automations/export-produits.auto.yaml"],
  ["mock", "mocks/*.mock.yaml", "mocks/users.mock.yaml"],
  ["load", "loads/*.load.yaml", undefined],
];

const TEXT = {
  en: {
    title: "Format reference",
    intro:
      "Every field of every file of a collection, format 1. This page is generated from the JSON Schemas of the application; the rules are in [File format](format.md).",
    shared: "Shared types",
    schema: "JSON Schema",
    example: "Example",
    head: ["Field", "Type", "Description"],
    required: "required",
    default: "default",
    list: "list of",
    map: "map of",
    any: "any value",
    oneOf: "One of:",
    values: "Values:",
    others: "other fields of this type",
  },
  fr: {
    title: "Référence du format",
    intro:
      "Tous les champs de tous les fichiers d’une collection, format 1. Cette page est générée depuis les JSON Schemas de l’application ; les règles sont dans [Format de fichiers](format.md).",
    shared: "Types partagés",
    schema: "JSON Schema",
    example: "Exemple",
    head: ["Champ", "Type", "Description"],
    required: "obligatoire",
    default: "par défaut",
    list: "liste de",
    map: "table de",
    any: "toute valeur",
    oneOf: "L’un de :",
    values: "Valeurs :",
    others: "autres champs de ce type",
  },
  es: {
    title: "Referencia del formato",
    intro:
      "Todos los campos de todos los archivos de una colección, formato 1. Esta página se genera a partir de los JSON Schemas de la aplicación; las reglas están en [Formato de archivos](format.md).",
    shared: "Tipos compartidos",
    schema: "JSON Schema",
    example: "Ejemplo",
    head: ["Campo", "Tipo", "Descripción"],
    required: "obligatorio",
    default: "por defecto",
    list: "lista de",
    map: "tabla de",
    any: "cualquier valor",
    oneOf: "Uno de:",
    values: "Valores:",
    others: "otros campos de este tipo",
  },
};

/** Retire les renvois aux plans du dépôt, sans intérêt pour un lecteur du site. */
function withoutPlans(text) {
  return text
    .replace(/\s*\((?:plan|lot) \w+(?:, P\d)?\)/g, "")
    .replace(/\(plan \d+, /g, "(")
    .replace(/, plan \d+\)/g, ")");
}

/** Page Markdown de référence, tirée de `schemas/` ; échoue si une description n'est pas traduite. */
export function formatReference(lang, root) {
  const text = TEXT[lang];
  const translations = JSON.parse(
    readFileSync(join(root, "apps", "docs", "content", "format.json"), "utf8"),
  );
  const shared = new Map();
  const out = [`# ${text.title}`, "", text.intro, ""];

  const describe = (schema) => {
    if (!schema.description) return "";
    // Le bloc YAML de certaines descriptions ne tient pas dans une cellule.
    const french = schema.description.replace(/\s+/g, " ").trim();
    const translated = lang === "fr" ? french : translations[french]?.[lang];
    if (!translated)
      throw new Error(`content/format.json : description sans traduction « ${french} »`);
    return withoutPlans(translated.replace(/\s*```.*```/, ""));
  };
  const cell = (value) => value.replaceAll("|", "\\|");
  const type = (schema) => {
    if (schema === true || !Object.keys(schema).some((key) => key !== "description"))
      return text.any;
    if (schema.$ref) {
      const name = schema.$ref.split("/").pop();
      return `[${name}](#${name.toLowerCase()})`;
    }
    if (schema.const !== undefined) return `\`${JSON.stringify(schema.const)}\``;
    if (schema.enum) return schema.enum.map((value) => `\`${value}\``).join(", ");
    const variants = schema.oneOf ?? schema.anyOf;
    if (variants) return [...new Set(variants.map(type))].join(` ${"/"} `);
    if (schema.type === "array") return `${text.list} ${type(schema.items ?? {})}`;
    if (schema.type === "object") {
      if (typeof schema.additionalProperties === "object")
        return `${text.map} ${type(schema.additionalProperties)}`;
      if (schema.properties) return `{ ${Object.keys(schema.properties).join(", ")} }`;
    }
    if (!schema.type) return text.any;
    return [schema.type].flat().join(" / ");
  };
  const fields = (schema) => {
    const required = new Set(schema.required ?? []);
    out.push(`| ${text.head.join(" | ")} |`, "| --- | --- | --- |");
    for (const [name, field] of Object.entries(schema.properties)) {
      const notes = [];
      if (field.default !== undefined)
        notes.push(`${text.default} \`${JSON.stringify(field.default)}\``);
      else if (required.has(name)) notes.push(text.required);
      const kind = type(field) + (notes.length ? ` (${notes.join(", ")})` : "");
      out.push(`| \`${name}\` | ${cell(kind)} | ${cell(describe(field))} |`);
    }
    out.push("");
  };
  const body = (schema) => {
    const variants = schema.oneOf ?? schema.anyOf;
    if (schema.properties) fields(schema);
    else if (schema.enum) out.push(`${text.values} ${type(schema)}`, "");
    else if (variants) {
      out.push(text.oneOf, "");
      for (const variant of variants) {
        const note = describe(variant);
        const kind = variant.properties?.type?.const;
        if (kind) {
          const rest = Object.keys(variant.properties).filter((name) => name !== "type");
          const named = rest.map((name) => `\`${name}\``).join(", ");
          const more = variant.additionalProperties === true ? text.others : "";
          const detail = [named, more].filter(Boolean).join(", ");
          out.push(`- \`type: ${kind}\`${detail ? `: ${detail}` : ""}`);
        } else out.push(`- ${type(variant)}${note ? `: ${note}` : ""}`);
      }
      out.push("");
    } else out.push(type({ ...schema, description: undefined }), "");
  };

  for (const [name, path, example] of KINDS) {
    const schema = JSON.parse(readFileSync(join(root, "schemas", `${name}.schema.json`), "utf8"));
    for (const [key, value] of Object.entries(schema.$defs ?? {})) shared.set(key, value);
    out.push(`## \`${path}\``, "", describe(schema), "");
    out.push(`${text.schema}: [\`${name}.schema.json\`](/schemas/${name}.schema.json)`, "");
    fields(schema);
    if (example) {
      const file = join(root, "crates", "uf-store", "tests", "canonical", ...example.split("/"));
      const yaml = readFileSync(file, "utf8").replaceAll("\r\n", "\n").trimEnd();
      out.push(`${text.example} (\`${example}\`)`, "", "````yaml", yaml, "````", "");
    }
  }
  out.push(`## ${text.shared}`, "");
  for (const [name, schema] of [...shared].sort(([a], [b]) => a.localeCompare(b, "en"))) {
    out.push(`### ${name}`, "");
    const note = describe(schema);
    if (note) out.push(note, "");
    body(schema);
  }
  const page = out.join("\n");
  const leftover = /\bplan \d+/.exec(page);
  if (leftover) throw new Error(`référence du format : renvoi interne « ${leftover[0]} »`);
  return page;
}
