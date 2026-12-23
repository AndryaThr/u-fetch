import type { Completion, CompletionContext, CompletionResult } from "@codemirror/autocomplete";
import { json, jsonLanguage } from "@codemirror/lang-json";
import { syntaxTree } from "@codemirror/language";
import type { EditorState, Extension } from "@codemirror/state";

type SyntaxNode = ReturnType<ReturnType<typeof syntaxTree>["resolveInner"]>;

/** Partie de JSON Schema que le cœur produit (messages gRPC). */
export interface JsonSchema {
  $ref?: string;
  $defs?: Record<string, JsonSchema>;
  type?: string;
  description?: string;
  enum?: string[];
  properties?: Record<string, JsonSchema>;
  additionalProperties?: JsonSchema | boolean;
  items?: JsonSchema;
}

const PREFIX = "#/$defs/";

function nameOf(state: EditorState, property: SyntaxNode): string | undefined {
  const key = property.getChild("PropertyName");
  if (!key) return undefined;
  try {
    return JSON.parse(state.sliceDoc(key.from, key.to)) as string;
  } catch {
    return undefined;
  }
}

/** Schéma de la valeur `node`, en descendant depuis la racine du document. */
function schemaOf(state: EditorState, node: SyntaxNode | null, root: JsonSchema) {
  const follow = (schema: JsonSchema | undefined) =>
    schema?.$ref ? root.$defs?.[schema.$ref.slice(PREFIX.length)] : schema;
  const path: (string | undefined)[] = [];
  for (let at = node; at; at = at.parent) {
    if (at.name === "Property") path.push(nameOf(state, at));
    // Un élément de tableau n'a pas de nom.
    else if (at.parent?.name === "Array") path.push(undefined);
  }
  let schema = follow(root);
  for (const name of path.reverse()) {
    const other = schema?.additionalProperties;
    const next =
      name === undefined
        ? schema?.items
        : (schema?.properties?.[name] ?? (typeof other === "object" ? other : undefined));
    schema = follow(next);
  }
  return schema;
}

/** Clés de l'objet autour du curseur, ou valeurs admises à cet endroit. */
export function completeJson(context: CompletionContext, root: JsonSchema) {
  const { state, pos } = context;
  const node = syntaxTree(state).resolveInner(pos, -1);
  const typed = node.name === "PropertyName" || node.name === "String" ? node : undefined;
  if (typed && pos === typed.to && pos - typed.from > 1 && !context.explicit) return null;
  const from = typed?.from ?? context.matchBefore(/\w*/)?.from ?? pos;
  const before = state.sliceDoc(0, from).trimEnd().at(-1);
  if (!typed && from === pos && !context.explicit) return null;
  const to = typed ? typed.to : pos;
  const result = (options: Completion[]): CompletionResult | null =>
    options.length ? { from, to, options, validFor: /^"?[\w.]*$/ } : null;

  let holder: SyntaxNode | null = typed?.name === "PropertyName" ? typed.parent : node;
  if (before === ":" || (before === "[" && typed) || typed?.name === "String") {
    const schema = schemaOf(state, holder, root);
    const values = schema?.type === "boolean" ? ["true", "false"] : undefined;
    return result(
      (values ?? schema?.enum?.map((value) => JSON.stringify(value)) ?? []).map((label) => ({
        label,
        type: "enum",
      })),
    );
  }
  if (before !== "{" && before !== ",") return null;
  while (holder && holder.name !== "Object") holder = holder.parent;
  if (!holder) return null;
  const schema = schemaOf(state, holder, root);
  const written = new Set(
    holder
      .getChildren("Property")
      .filter((property) => property.from !== from)
      .map((property) => nameOf(state, property)),
  );
  const colon = /^\s*:/.test(state.sliceDoc(to, to + 20)) ? "" : ": ";
  return result(
    Object.entries(schema?.properties ?? {})
      .filter(([name]) => !written.has(name))
      .map(([name, { type, description, $ref }]) => ({
        label: JSON.stringify(name),
        displayLabel: name,
        detail: type ?? $ref?.slice(PREFIX.length).split(".").at(-1),
        info: description,
        type: "property",
        apply: JSON.stringify(name) + colon,
      })),
  );
}

/** Langage JSON dont les clés et les valeurs sont proposées d'après un schéma. */
export const jsonWith = (schema: JsonSchema): Extension => [
  json(),
  jsonLanguage.data.of({
    autocomplete: (context: CompletionContext) => completeJson(context, schema),
  }),
];
