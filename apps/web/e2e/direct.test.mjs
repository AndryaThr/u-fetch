// Critères des plans 66 et 68 : l'application entière dans le navigateur, sans
// agent, chez un hébergeur de fichiers ordinaire, puis par un relais d'équipe.
import assert from "node:assert/strict";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { enter, erase, root, temporary, visit } from "./harness.mjs";
import { api, hosting } from "./servers.mjs";

let dir;
let site;
let server;
let w;

before(async () => {
  dir = temporary();
  site = await hosting(join(root, "apps/web/dist"), "/app/");
  server = await api();
  w = await visit(dir, "en-US");
});

after(async () => {
  await w?.context.close();
  await site?.close();
  await server?.close();
  erase(dir);
});

const home = () => w.page.getByRole("button", { name: "New collection" }).first();

/** Envoie la requête ouverte à l'API, sous le chemin `path`. */
async function send(path) {
  const { page } = w;
  await page.getByLabel("URL", { exact: true }).fill(`http://127.0.0.1:${server.port}${path}`);
  await page.getByRole("button", { name: "Send", exact: true }).click();
}

test("sans en-têtes de l'hébergeur, la page s'isole et démarre", async () => {
  const { page } = w;
  await page.goto(`http://127.0.0.1:${site.port}/app/`);
  // Rien n'est gardé avant l'accord ; ensuite, la notice ne revient plus.
  await page.getByRole("link", { name: "Privacy policy" }).waitFor();
  assert.equal(await page.evaluate(() => localStorage.length), 0);
  await enter(page);
  await home().waitFor();
  assert.ok(await page.evaluate(() => crossOriginIsolated));
});

test("une collection se crée dans le navigateur et une requête part", async () => {
  const { page } = w;
  await home().click();
  const dialog = page.getByRole("dialog");
  await dialog.locator("input").first().fill("Shop");
  await dialog.getByRole("button", { name: "Browse…" }).click();
  await page.getByRole("button", { name: "In the browser" }).click();
  await page.getByLabel("Folder name").fill("work");
  await page.keyboard.press("Enter");
  await dialog.getByRole("button", { name: "Create" }).click();
  await page.getByText("/collections/work/shop").first().waitFor();
  await page.getByRole("button", { name: "New request" }).click();
  await page.getByRole("menuitem", { name: "New request" }).click();
  // Le nom se modifie sur place.
  const name = page.getByRole("tree").getByRole("textbox");
  await name.fill("Orders");
  await name.press("Enter");
  await name.waitFor({ state: "detached" });
  await page.getByRole("treeitem", { name: /Orders/ }).click();
  await send("/open/orders");
  await page.getByText("200", { exact: false }).first().waitFor();
  await page.getByText("/open/orders").last().waitFor();
});

test("un dossier se renomme avec ce qu'il contient", async () => {
  const { page } = w;
  const tree = page.getByRole("tree");
  const rename = async (name) => {
    const box = tree.getByRole("textbox");
    await box.fill(name);
    await box.press("Enter");
    await box.waitFor({ state: "detached" });
  };
  await page.getByRole("button", { name: "New request" }).click();
  await page.getByRole("menuitem", { name: "New folder" }).click();
  await rename("Catalog");
  await tree.getByRole("treeitem", { name: /Catalog/ }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "New request" }).click();
  await rename("List");
  await tree.getByRole("treeitem", { name: /List/ }).waitFor();
  await tree.getByRole("treeitem", { name: /Catalog/ }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "Rename" }).click();
  await rename("Products");
  await tree.getByRole("treeitem", { name: /Products/ }).waitFor();
  // Relu depuis le stockage : le dossier et sa requête ont bougé ensemble.
  const files = await page.evaluate(async () => {
    const names = [];
    const visit = async (directory, path) => {
      for await (const [name, handle] of directory.entries())
        if (handle.kind === "directory") await visit(handle, `${path}/${name}`);
        else names.push(`${path}/${name}`);
    };
    await visit(await navigator.storage.getDirectory(), "");
    return names.filter((name) => name.includes("/shop/collection/"));
  });
  assert.deepEqual(files.map((name) => name.split("/collection/")[1]).toSorted(), [
    "_folder.yaml",
    "orders.req.yaml",
    "products/_folder.yaml",
    "products/list.req.yaml",
  ]);
});

test("les fonctions du bureau tiennent en une entrée, avec le téléchargement", async () => {
  const { page } = w;
  const rail = page.getByRole("navigation").first();
  assert.equal(await rail.getByRole("button", { name: "Git" }).count(), 0);
  await rail.getByRole("button", { name: "More features in the desktop app" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByText("Automations", { exact: true }).waitFor();
  const link = dialog.getByRole("link");
  assert.equal(await link.getAttribute("href"), "https://u-fetch.herilanto.com/downloads/");
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });
});

test("le petit panneau de paramètres change le thème", async () => {
  const { page } = w;
  await page
    .getByRole("navigation")
    .first()
    .getByRole("button", { name: /^Settings/ })
    .click();
  const dialog = page.getByRole("dialog", { name: "Settings" });
  await dialog.getByText("Dark", { exact: true }).click();
  await page.locator("html[data-mode=dark]").waitFor({ state: "attached" });
  await page.keyboard.press("Escape");
  await dialog.waitFor({ state: "detached" });
});

test("une API qui n'autorise pas la page : l'agent est proposé", async () => {
  const { page } = w;
  await send("/closed");
  await page.getByRole("status").filter({ hasText: "CORS" }).waitFor();
  for (const [name, path] of [
    ["Browser limits", "docs/browser-limits/"],
    ["Download the desktop app", "downloads/"],
  ])
    assert.match(
      await page.getByRole("link", { name }).getAttribute("href"),
      new RegExp(`${path}$`),
    );
  await page.getByRole("button", { name: "Use an agent or a relay" }).click();
  await page.getByLabel("Link or token").waitFor();
  await page.keyboard.press("Escape");
  // La seule erreur de la console est ce refus, écrit par le navigateur.
  assert.deepEqual(
    w.problems.filter((problem) => !/CORS policy|ERR_FAILED/.test(problem)),
    [],
  );
});

test("aperçu d'une page : ce que CORS refuse est compté et expliqué", async () => {
  const { page } = w;
  await send("/open/page");
  await page.getByRole("tab", { name: "Preview" }).click();
  await page.getByRole("button", { name: "Load", exact: true }).click();
  await page.getByText(/1 resource loaded\. 1 not loaded/).waitFor();
  await page.getByText(/Some servers do not let this page read their files/).waitFor();
  const image = page.frameLocator('iframe[title="Preview"]').getByAltText("a");
  assert.equal(await image.evaluate((node) => node.naturalWidth), 7);
});

test("un second onglet attend, puis démarre quand le premier se ferme", async () => {
  const { context, page } = w;
  const second = await context.newPage();
  await second.goto(page.url());
  await second.getByText(/already open in another tab/).waitFor();
  // Verrou de SQLite laissé par une page fermée en pleine écriture : sans effet.
  await second.evaluate(async () => {
    const root = await navigator.storage.getDirectory();
    const data = await (await root.getDirectoryHandle("data")).getDirectoryHandle("u-fetch");
    await data.getDirectoryHandle("global.db.lock", { create: true });
  });
  await page.goto("about:blank");
  await second.getByText("Shop", { exact: true }).first().waitFor();
  await second.close();
  await page.goto(`http://127.0.0.1:${site.port}/app/`);
  await page.getByText("Shop", { exact: true }).first().waitFor();
});

test("tout reste après la fermeture, même sans réseau", async () => {
  const { page } = w;
  await page.evaluate(() => navigator.serviceWorker.ready);
  await site.close();
  await page.goto("about:blank");
  await page.goto(`http://127.0.0.1:${site.port}/app/`);
  await page.getByText("Shop", { exact: true }).first().waitFor();
});

test("aucun hôte étranger", () => {
  const { hosts } = w;
  assert.deepEqual(
    [...hosts].toSorted(),
    [site, server].map((s) => `127.0.0.1:${s.port}`).toSorted(),
  );
});
