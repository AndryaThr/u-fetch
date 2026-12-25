// Écrit `cases/oracle.yaml` : des expressions évaluées par le vrai bac à sable de
// Postman (`postman-sandbox`, installé avec Newman par `cargo xtask e2e --newman`).
//   node tests/pm-compat/oracle.mjs
import { readFileSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";

const root = new URL("../../", import.meta.url);
const require = createRequire(new URL("target/e2e/newman/package.json", root));
const sandbox = require("postman-sandbox");

// Même contexte par défaut que `tests/pm_compat.rs`.
const context = {
  request: {
    url: "https://api.test/products/1?x=1",
    method: "GET",
    header: [{ key: "Accept", value: "application/json" }],
  },
  response: {
    code: 200,
    status: "OK",
    header: [
      { key: "Content-Type", value: "application/json; charset=utf-8" },
      { key: "X-Request-Id", value: "abc" },
      { key: "Set-Cookie", value: "session=s1; Path=/; HttpOnly" },
    ],
    body: '{"id":1,"name":"Widget","price":9.5,"tags":["a","b"],"nested":{"deep":{"value":true}},"items":[{"id":1,"qty":2},{"id":2,"qty":5}]}',
    responseTime: 42,
  },
  cookies: [{ name: "session", value: "s1", domain: "api.test", path: "/" }],
  environment: { values: [{ key: "env", value: "e" }] },
  globals: { values: [{ key: "glob", value: "g" }] },
  collectionVariables: { values: [{ key: "coll", value: "c" }] },
  data: { row: "r" },
};

const groups = readFileSync(new URL("oracle.txt", import.meta.url), "utf8")
  .split(/^# /m)
  .slice(1)
  .map((block) => {
    const [name, ...lines] = block.split(/\r?\n/);
    return { name: name.trim(), lines: lines.filter((line) => line.trim()) };
  });

/** Une ligne de résultat par expression ; une exception en est un aussi. */
export const script = (lines) =>
  [
    "const show = (f) => { let v; try { v = f(); v = v === undefined ? 'undefined' : JSON.stringify(v); } catch (e) { v = 'throws'; } console.log(String(v)); };",
    ...lines.map(
      (line) =>
        `show(() => { ${/^\s*(return|const|let|var|for|if)\b/.test(line) ? line : `return (${line})`} });`,
    ),
  ].join("\n");

const run = (code) =>
  new Promise((resolve, reject) => {
    sandbox.createContext((error, box) => {
      if (error) return reject(error);
      const logs = [];
      box.on("console", (_cursor, level, ...args) => level === "log" && logs.push(args.join(" ")));
      box.on("error", reject);
      box.execute(
        { listen: "test", script: { exec: code.split("\n"), type: "text/javascript" } },
        { context, legacy: { _itemId: "req-1", _itemName: "Get product" }, timeout: 10_000 },
        (failure) => {
          box.dispose();
          if (failure) reject(failure);
          else resolve(logs);
        },
      );
    });
  });

let out = "# Écrit par `oracle.mjs` : réponses du bac à sable de Postman.\ncases:\n";
for (const { name, lines } of groups) {
  const code = script(lines);
  const logs = await run(code);
  if (logs.length !== lines.length) throw new Error(`${name} : ${logs.length} / ${lines.length}`);
  out += `  - name: ${JSON.stringify(`oracle ${name}`)}\n    variables: { environment: { env: e }, global: { glob: g }, collection: { coll: c }, data: { row: r } }\n    script: ${JSON.stringify(code)}\n    expected:\n      logs:\n`;
  out += logs.map((log) => `        - ${JSON.stringify(log)}\n`).join("");
}
writeFileSync(new URL("cases/oracle.yaml", import.meta.url), out);
