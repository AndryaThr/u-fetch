import { EditorState } from "@tiptap/pm/state";
import { describe, expect, it } from "vitest";
import { openMarkdown, richSchema } from "./markdown";

const schema = richSchema();
const RICH = `# Users API

Get a **user** by *id*, with \`GET /users/{{user_id}}\` and ~~v1~~.
Second line of the same paragraph.

* star list
* **bold \`code\`** and [link](https://example.com "Title")
    * nested

1) one
2) two

- [ ] to do
- [x] done

> quote
> on two lines

\`\`\`json title=x
{"a": 1}
\`\`\`

| Name | Type |
|:-----|-----:|
| \`id\`  | a \\| b |

***

Line  
break
`;
const ODD = `Setext title
============

<details><summary>More</summary>

Text with ![image](https://example.com/a.png) and <br> html.

</details>

A note[^1] and a [reference][r].

[^1]: The note.
[r]: https://example.com

- [ ] mixed
- list

    indented code

+ loose

+ list


Two blank lines above, no final newline`;

const names = (text: string) => {
  const out: string[] = [];
  openMarkdown(schema, text).doc.forEach((node) => void out.push(node.type.name));
  return out;
};
/** Ajoute `text` à la fin du bloc de rang `index`. */
function append(source: string, index: number, text: string) {
  const { doc, write } = openMarkdown(schema, source);
  const state = EditorState.create({ doc });
  let end = 0;
  for (let i = 0; i <= index; i++) end += doc.child(i).nodeSize;
  return write(state.apply(state.tr.insertText(text, end - 1)).doc);
}

describe("markdown de l'éditeur riche", () => {
  it.each([RICH, ODD, "", "\n\n  text\n\n", RICH.replaceAll("\n", "\r\n")])(
    "ouvert sans modification, le texte reste identique (%#)",
    (text) => {
      const { doc, write } = openMarkdown(schema, text);
      expect(write(doc)).toBe(text);
      // Même un document reconstruit bloc à bloc garde ses octets.
      const copy = doc.type.create(null, doc.content);
      if (text.trim()) expect(write(copy)).toBe(text);
    },
  );

  it("représente le markdown courant, et garde brut le reste", () => {
    expect(names(RICH)).not.toContain("rawBlock");
    const odd = names(ODD);
    expect(odd[0]).toBe("heading");
    expect(odd.filter((name) => name === "rawBlock").length).toBeGreaterThan(3);
  });

  it("modifier un bloc ne réécrit que lui", () => {
    expect(append(RICH, 0, " v2")).toBe(RICH.replace("# Users API", "# Users API v2"));
    expect(append(ODD, 0, "!")).toBe(ODD.replace(/^.*\n=+/, "# Setext title!"));
    expect(append(RICH, 1, "!")).toContain("`GET /users/{{user_id}}`");
  });

  it("échappe le texte tapé, pas les variables", () => {
    const text = append("Hello", 0, " *not italic* {{my_var_x}} <b> # a_b_c");
    expect(text).toContain("{{my_var_x}}");
    const again = openMarkdown(schema, text).doc;
    expect(again.textContent).toBe("Hello *not italic* {{my_var_x}} <b> # a_b_c");
    expect(again.child(0).childCount).toBe(1);
  });

  it("une espace en fin de paragraphe disparaît", () => {
    expect(append("Hello", 0, " ")).toBe("Hello");
  });

  it("une espace au bord d'un mot en gras ne casse pas le gras", () => {
    const { bold } = schema.marks;
    const doc = schema.node("doc", null, [
      schema.node("paragraph", null, [
        schema.text("a"),
        schema.text(" b ", [bold!.create()]),
        schema.text("c"),
      ]),
    ]);
    expect(openMarkdown(schema, "").write(doc)).toBe("a **b** c");
  });
});

/** Textes de `description` d'un export Postman ou OpenAPI. */
function descriptions(value: unknown, out: string[] = []): string[] {
  if (Array.isArray(value)) for (const item of value) descriptions(item, out);
  else if (value && typeof value === "object")
    for (const [key, item] of Object.entries(value))
      if (key === "description" && typeof item === "string") out.push(item);
      else descriptions(item, out);
  return out;
}

describe("descriptions importées", () => {
  const files = import.meta.glob<string>(
    [
      "../../../../tests/corpus/markdown/*.json",
      "../../../../crates/uf-convert/tests/corpus/*/*.json",
    ],
    {
      query: "?raw",
      import: "default",
      eager: true,
    },
  );
  const texts = [
    ...new Set(
      Object.values(files).flatMap((text) => {
        try {
          return descriptions(JSON.parse(text));
        } catch {
          return [];
        }
      }),
    ),
  ];
  it("s'ouvrent sans changer, et se relisent pareil une fois réécrites", () => {
    expect(texts.length).toBeGreaterThan(20);
    let raw = 0;
    let blocks = 0;
    for (const text of texts) {
      const { doc, write } = openMarkdown(schema, text);
      expect(write(doc.type.create(null, doc.content))).toBe(text);
      // Tous les blocs refaits : l'éditeur ne connaît plus leur texte d'origine.
      const rewritten = openMarkdown(schema, "").write(doc);
      expect(openMarkdown(schema, rewritten).doc.textContent).toBe(doc.textContent);
      doc.forEach((node) => {
        blocks++;
        if (node.type.name === "rawBlock") raw++;
      });
    }
    // Presque tout se modifie en texte mis en forme.
    expect(raw / blocks).toBeLessThan(0.1);
  });
});
