// Le même dossier partout : le runner et les automatisations donnent les mêmes
// résultats par le `ufetch` natif et par l'agent (plan 67) ; la page seule ouvre ce
// dossier sans rien y perdre et dit ce qu'elle laisse au bureau (plan 83).
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { enter, erase, portable, root, serve, stop, temporary, visit } from "./harness.mjs";
import { api, hosting } from "./servers.mjs";

let dir;
let site;
let server;
let w;
let native;
let files;

/** Dossier partagé : scripts, variables, sous-dossier, test en échec, automatisation. */
const fixture = (url) => ({
  "ufetch.yaml": "format: 1\nid: C1\nname: Shop\n",
  ".gitignore": ".ufetch/\n",
  "collection/_folder.yaml": `format: 1
id: ROOT
variables:
  - { name: baseUrl, value: "${url}" }
`,
  "collection/01-login.req.yaml": `format: 1
id: LOGIN
name: Login
method: GET
url: "{{baseUrl}}/open/login"
params: [{ name: user, value: "{{user}}" }]
scripts:
  preRequest: |
    const _ = require("lodash");
    pm.variables.set("user", _.kebabCase("Ada Lovelace"));
  postResponse: |
    pm.collectionVariables.set("token", CryptoJS.SHA256(pm.response.json().path).toString());
    pm.test("nom envoyé", () => pm.expect(pm.response.json().path).to.include("ada-lovelace"));
`,
  "collection/catalog/_folder.yaml": `format: 1
id: CATALOG
scripts:
  postResponse: |
    pm.test("du dossier", () => pm.response.to.have.status(200));
`,
  "collection/catalog/02-list.req.yaml": `format: 1
id: LIST
name: List
method: GET
url: "{{baseUrl}}/open/items?page=1&size=10&token={{token}}"
scripts:
  postResponse: |
    const { items, total } = pm.response.json();
    pm.test("dix éléments", () => pm.expect(items).to.have.lengthOf(10));
    pm.test("total faux", () => pm.expect(total).to.eql(24));
    pm.test("total lisible", () => pm.expect(\`\${total} é\`).to.match(/^25/));
`,
  "collection/chart.req.yaml": `format: 1
id: CHART
name: Chart
method: GET
url: "{{baseUrl}}/open/chart"
scripts:
  postResponse: |
    pm.visualizer.set("<h1 id='t'>{{title}}</h1><script>document.getElementById('t').dataset.seen = self.origin + pm.getData().title</script>", { title: "Orders" });
`,
  "automations/export.auto.yaml": `format: 1
id: A1
name: Export
steps:
  - id: kinds
    loop: { forEach: { file: data/kinds.csv }, as: kind }
    http: { method: GET, url: "{{baseUrl}}/open/{{loop.kind.name}}", params: [{ name: n, value: "{{loop.index}}" }] }
  - id: pages
    http: { method: GET, url: "{{baseUrl}}/open/items?size=10" }
    collect: $.items[*]
    paginate: { type: page, param: page, limit: 10 }
  - id: scripted
    if: "{{ len(steps.pages.collected) == 25 }}"
    request: LOGIN
outputs:
  - { from: steps.pages.collected, file: exports/items.csv, columns: [id, kind] }
  - { from: steps.pages.collected, file: exports/items.jsonl }
`,
  "data/kinds.csv": "name,label\nodd,Impair\neven,Pair\n",
});

/** Requête dont l'authentification n'existe que sur le bureau. */
const LOCKED = `format: 1
id: LOCKED
name: Locked
method: GET
url: "{{baseUrl}}/open/locked"
auth: { type: digest, username: ada, password: p }
`;

const OUTPUTS = ["exports/items.csv", "exports/items.jsonl"];

const written = (folder) => OUTPUTS.map((name) => readFileSync(join(dir, folder, name), "utf8"));

/** Rapport sans les durées. */
const timeless = (report) =>
  JSON.parse(JSON.stringify(report, (key, value) => (/durationMs/i.test(key) ? undefined : value)));

async function ufetch(...args) {
  const child = spawn(native, args, { cwd: dir, stdio: ["ignore", "pipe", "pipe"] });
  const out = [];
  for (const stream of [child.stdout, child.stderr]) stream.on("data", (part) => out.push(part));
  const [code] = await once(child, "close");
  return { code, text: Buffer.concat(out).toString() };
}

/** Ouvre la collection, l'exécute et rend le rapport téléchargé. */
async function report(page) {
  await page.getByText("Shop", { exact: true }).first().dblclick();
  await page.getByRole("treeitem", { name: /Login/ }).click();
  await page.getByRole("tab", { name: "Scripts" }).click();
  await page.getByRole("button", { name: "Approve scripts" }).click();
  await page.getByRole("button", { name: "Run collection" }).click();
  await page.getByRole("button", { name: "Select all" }).click();
  await page.getByRole("button", { name: "Start the run" }).click();
  const [download] = await Promise.all([
    page.waitForEvent("download"),
    page.getByRole("button", { name: "json", exact: true }).click(),
  ]);
  return timeless(JSON.parse(readFileSync(await download.path(), "utf8")));
}

/** Envoie la requête au visualiseur : son gabarit s'affiche dans une page isolée. */
async function draw(page) {
  await page.getByRole("treeitem", { name: /Chart/ }).click();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByRole("tab", { name: "Visualization" }).click();
  const title = page.frameLocator("iframe").locator("#t[data-seen]");
  assert.equal(await title.textContent(), "Orders");
  // « null » : une origine opaque, sans accès à l'application.
  assert.equal(await title.getAttribute("data-seen"), "nullOrders");
}

/** Exécute l'automatisation. */
async function automate(page) {
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await page.getByRole("treeitem", { name: /Export/ }).click();
  await page.getByRole("button", { name: "Run", exact: true }).click();
  await page.getByText(/^Completed in/).waitFor();
}

before(async () => {
  dir = temporary();
  native = portable(dir);
  site = await hosting(join(root, "apps/web/dist"));
  server = await api();
  files = fixture(`http://127.0.0.1:${server.port}`);
  // Un dossier pour le natif, un autre pour l'agent : leurs fichiers se comparent.
  for (const folder of ["shop", "agent/shop"]) {
    for (const [name, text] of Object.entries(files)) {
      const path = join(dir, folder, name);
      mkdirSync(dirname(path), { recursive: true });
      writeFileSync(path, text);
    }
  }
  w = await visit(dir, "en-US");
  // Le sélecteur de dossiers est une fenêtre du système : le test répond à sa place
  // par un dossier du navigateur, que le cœur traite comme un dossier du disque.
  await w.context.addInitScript(() => {
    window.showDirectoryPicker = async () =>
      (await navigator.storage.getDirectory()).getDirectoryHandle("disk");
  });
});

after(async () => {
  await w?.context.close();
  await site?.close();
  await server?.close();
  erase(dir);
});

/** Fichiers du dossier que la page a ouvert, tels qu'ils sont écrits. */
const inPage = (page, names) =>
  page.evaluate(async (all) => {
    const top = await (await navigator.storage.getDirectory()).getDirectoryHandle("disk");
    const read = async (name) => {
      const parts = name.split("/");
      let folder = top;
      for (const part of parts.slice(0, -1)) folder = await folder.getDirectoryHandle(part);
      return (await (await folder.getFileHandle(parts.at(-1))).getFile()).text();
    };
    return Object.fromEntries(await Promise.all(all.map(async (n) => [n, await read(n)])));
  }, names);

test("la page ouvre le dossier, et marque ce qui reste au bureau", async () => {
  const { page } = w;
  files["collection/locked.req.yaml"] = LOCKED;
  await page.goto(`http://127.0.0.1:${site.port}/`);
  await enter(page);
  await page.getByRole("button", { name: "Add folder" }).waitFor();
  await page.evaluate(async (all) => {
    const top = await navigator.storage.getDirectory();
    const disk = await top.getDirectoryHandle("disk", { create: true });
    for (const [name, text] of Object.entries(all)) {
      const parts = name.split("/");
      let folder = disk;
      for (const part of parts.slice(0, -1))
        folder = await folder.getDirectoryHandle(part, { create: true });
      const out = await (
        await folder.getFileHandle(parts.at(-1), { create: true })
      ).createWritable();
      await out.write(text);
      await out.close();
    }
  }, files);
  await page.getByRole("button", { name: "Add folder" }).click();
  await page.getByRole("button", { name: "Folder on this computer" }).click();
  await page.getByText("Shop", { exact: true }).first().dblclick();
  const item = page.getByRole("treeitem", { name: /Export/ });
  await item.getByText("desktop only").waitFor();
  await item.click();
  await page.getByText(/opens in the desktop app/).waitFor();
});

test("une requête part sans ses scripts, et le dit", async () => {
  const { page } = w;
  await page.getByRole("treeitem", { name: /Login/ }).click();
  await page.getByText(/sent without running them/).waitFor();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  // Le script aurait remplacé `user` : la variable part telle quelle.
  await page.getByText("/open/login").last().waitFor();
  assert.equal(await page.getByText(/ada-lovelace/).count(), 0);
});

test("une authentification du bureau bloque l'envoi", async () => {
  const { page } = w;
  await page.getByRole("treeitem", { name: /Locked/ }).click();
  await page
    .getByRole("alert")
    .filter({ hasText: "“Digest” is only in the desktop app" })
    .waitFor();
  assert.ok(await page.getByRole("button", { name: "Send", exact: true }).isDisabled());
});

test("aucun fichier n'a changé", async () => {
  assert.deepEqual(await inPage(w.page, Object.keys(files)), files);
});

test("une connexion OAuth revient dans la page, et son jeton part", async () => {
  const { page, context } = w;
  const url = `http://127.0.0.1:${server.port}/open`;
  await page.evaluate(async (text) => {
    const top = await (await navigator.storage.getDirectory()).getDirectoryHandle("disk");
    const folder = await top.getDirectoryHandle("collection");
    const handle = await folder.getFileHandle("03-me.req.yaml", { create: true });
    const out = await handle.createWritable();
    await out.write(text);
    await out.close();
  }, `format: 1\nid: ME\nname: Me\nmethod: GET\nurl: "${url}/me"\nauth: { type: oauth2, grantType: authorization_code, authUrl: "${url}/authorize", tokenUrl: "${url}/token", clientId: web, pkce: true }\n`);
  await page.reload();
  await page.getByText("Shop", { exact: true }).first().dblclick();
  await page.getByRole("treeitem", { name: /Me$/ }).click();
  await page.getByRole("tab", { name: "Auth" }).click();
  await page.getByRole("button", { name: "Get a token" }).click();
  const [login] = await Promise.all([
    context.waitForEvent("page"),
    page.getByRole("button", { name: "Open the page" }).click(),
  ]);
  await login.getByText("You are signed in").waitFor();
  assert.equal(new URL(login.url()).search, "");
  await login.close();
  for (const label of ["Passphrase", "Passphrase again"]) {
    await page.getByLabel(label, { exact: true }).fill("une phrase de passe");
    await page.keyboard.press("Enter");
  }
  await page.getByRole("button", { name: "Get a new token" }).waitFor();
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("Bearer jeton-oauth").first().waitFor();
});

test("par l'agent, le rapport et les fichiers sont ceux du natif", async () => {
  const run = await ufetch(
    "run",
    "shop",
    "--trust",
    "-r",
    "json",
    "--reporter-json-export",
    "n.json",
  );
  assert.equal(run.code, 1, run.text);
  const expected = timeless(JSON.parse(readFileSync(join(dir, "n.json"), "utf8")));
  assert.equal(expected.results.length, 3, run.text);
  const automation = await ufetch("run", "shop/automations/export.auto.yaml", "--trust");
  assert.equal(automation.code, 0, automation.text);
  assert.equal(written("shop")[0].trim().split(/\r?\n/).length, 26);

  const home = join(dir, "agent");
  const agent = await serve(home);
  const browser = await visit(home, "en-US");
  try {
    const { page } = browser;
    await page.goto(agent.shown.link);
    await page.getByRole("button", { name: "Add folder" }).click();
    await page.getByLabel("Folder path").fill(join(home, "shop"));
    await page.getByRole("button", { name: "Choose" }).click();
    assert.deepEqual(await report(page), expected);
    await automate(page);
    assert.deepEqual(written("agent/shop"), written("shop"));
    await draw(page);
    assert.deepEqual(browser.problems, []);
  } finally {
    await browser.context.close();
    await stop(agent.child);
  }
});

test("aucune erreur dans la page", () => assert.deepEqual(w.problems, []));
