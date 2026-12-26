// Site, serveur et administration ensemble (plan 80), dans un navigateur sans fenêtre : un
// feedback écrit sur le site est reçu, trié, exporté puis supprimé.
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test, { after, before } from "node:test";
import { chromium } from "playwright-core";
import { ACCOUNT, start } from "./api.mjs";
import { administration, build } from "./build.mjs";

const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const dist = mkdtempSync(join(tmpdir(), "uf-admin-"));
const FILE = "u-fetch-0.1.0-setup.exe";
const RELEASES = [
  {
    version: "0.1.0",
    channel: "stable",
    date: "2026-01-02",
    files: [{ name: FILE, system: "windows", kind: "installer", size: 1, sha256: "ab".repeat(32) }],
  },
];
let running, browser;
const problems = [];

async function open(path, options = {}) {
  const context = await browser.newContext({
    viewport: { width: 1280, height: 900 },
    baseURL: running.base,
    locale: "en-US",
    // Un navigateur sans fenêtre s'annonce comme un robot, que le serveur ne compte pas.
    userAgent: "Mozilla/5.0 (Windows NT 10.0) Chrome/140.0 Safari/537.36",
    ...options,
  });
  const page = await context.newPage();
  page.setDefaultTimeout(10_000);
  page.on("pageerror", (error) => problems.push(`${path} : ${error.message}`));
  page.on("console", (message) => {
    // Le refus attendu d'une demande est affiché par le navigateur ; tout le reste compte.
    if (message.type() === "error" && !message.text().startsWith("Failed to load resource"))
      problems.push(`${path} : ${message.text()}`);
  });
  page.on("request", (request) => {
    if (!/^(data|blob):/.test(request.url()) && !request.url().startsWith(running.base))
      problems.push(`${path} appelle ${request.url()}`);
  });
  await page.goto(path);
  return page;
}

async function login(page) {
  await page.getByLabel(/^(Email|E-mail|Correo)/).fill(ACCOUNT.email);
  await page.getByLabel(/^(Password|Mot de passe|Contraseña)/).fill(ACCOUNT.password);
  await page.keyboard.press("Enter");
  await page.getByRole("navigation").first().waitFor();
}

async function accessible(page, name) {
  await page.evaluate(axe);
  const found = await page.evaluate(async () => {
    const { violations } = await window.axe.run(document, {
      runOnly: ["wcag2a", "wcag2aa", "wcag21a", "wcag21aa"],
    });
    return violations.map(({ id, nodes }) => `${id} : ${nodes.map((n) => n.html).join(" ")}`);
  });
  assert.deepEqual(found, [], name);
}

before(async () => {
  await build({ dist, releases: RELEASES });
  await administration(dist);
  running = await start({ dist });
  for (const channel of ["chrome", "msedge", "chromium"])
    browser ??= await chromium.launch({ channel }).catch(() => undefined);
  assert.ok(browser, "aucun navigateur installé");
});
after(async () => {
  await browser?.close();
  await running?.close();
  rmSync(dist, { recursive: true, force: true });
});

test("un feedback du site est reçu, trié, exporté et supprimé", async () => {
  const site = await open("/fr/feedback/");
  await site.getByRole("radio", { name: "Bug" }).check({ force: true });
  await site.getByLabel("Titre").fill('=HYPERLINK("http://evil.example")');
  await site.getByLabel("Message").fill('<img src="http://evil.example/x.png"> mon texte');
  await site.getByLabel(/^Étapes/).fill("1. Ouvrir\n2. Cliquer");
  await site.waitForTimeout(3_100);
  await site.getByRole("button", { name: "Envoyer", exact: true }).click();
  const ticket = await site.locator("[data-ticket]").filter({ hasText: /^UF-/ }).textContent();

  const page = await open("/admin/?view=feedback");
  await login(page);
  await page.getByRole("searchbox").fill("mon texte");
  await page.keyboard.press("Enter");
  await page.getByText("1 feedback", { exact: true }).waitFor();
  assert.match(page.url(), /search=mon\+texte/);
  // L'adresse garde les filtres.
  await page.reload();
  await page.getByText("1 feedback", { exact: true }).waitFor();

  await page.getByRole("button", { name: "Export as CSV" }).click();
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Password").fill("un mauvais mot de passe");
  await dialog.getByRole("button", { name: "Export as CSV" }).click();
  await dialog.getByText("Password refused.").waitFor();
  await dialog.getByLabel("Password").fill(ACCOUNT.password);
  const [file] = await Promise.all([
    page.waitForEvent("download"),
    dialog.getByRole("button", { name: "Export as CSV" }).click(),
  ]);
  assert.match(readFileSync(await file.path(), "utf8"), /"'=HYPERLINK/);

  await page.getByRole("button", { name: /HYPERLINK/ }).click();
  await page.getByText('<img src="http://evil.example/x.png"> mon texte').waitFor();
  assert.equal(await page.locator("article img, article a").count(), 0);
  await page.getByText(ticket).waitFor();
  await page.getByLabel("New status").selectOption("in-progress");
  await page.getByRole("button", { name: "Apply" }).click();
  await page.getByRole("heading", { name: "Changes of status" }).waitFor();
  await page.getByLabel("Internal note").fill("à revoir");
  await page.getByRole("button", { name: "Save the note" }).click();
  await page.getByRole("button", { name: "Back to the list" }).click();

  // Deux feedbacks d'exemple deviennent des doublons du nouveau, puis sont supprimés.
  await page.getByRole("button", { name: "Clear filters" }).click();
  await page.getByRole("checkbox", { name: "Select UF-" }).nth(1).check();
  await page.getByRole("checkbox", { name: "Select UF-" }).nth(2).check();
  await page.getByLabel("New status").selectOption("duplicate");
  await page.getByLabel("Original's number").fill(ticket.toLowerCase());
  await page.getByRole("button", { name: "Apply" }).click();
  await page.getByLabel("Status", { exact: true }).selectOption("duplicate");
  await page.getByText("2 feedbacks", { exact: true }).waitFor();
  await page.getByRole("checkbox", { name: "Select the whole page" }).check();
  await page.getByRole("button", { name: "Delete" }).click();
  await dialog.getByLabel("Password").fill(ACCOUNT.password);
  await dialog.getByRole("button", { name: "Delete" }).click();
  await page.getByText("0 feedbacks", { exact: true }).waitFor();

  await page.goto(`/admin/?view=feedback&ticket=${ticket}`);
  await page.getByRole("button", { name: "Delete" }).click();
  await dialog.getByRole("button", { name: "Delete" }).click();
  await page
    .getByText("300 feedbacks", { exact: true })
    .or(page.getByText("298 feedbacks"))
    .waitFor();
  await page.getByRole("button", { name: "Activity log" }).click();
  await page.getByText("Feedback exported").waitFor();
});

test("un secret est signalé, et le brouillon survit à un serveur arrêté", async () => {
  const page = await open("/feedback/");
  await page.getByLabel("Title").fill("A token");
  await page.getByLabel("Message", { exact: true }).fill(`ghp_${"a1B2".repeat(9)}`);
  await page.getByRole("button", { name: "Send", exact: true }).click();
  await page.getByText("This looks like a secret").waitFor();
  await page.route("**/api/feedback/**", (route) => route.abort());
  await page.getByRole("button", { name: "Send anyway" }).click();
  await page.getByText(/server cannot be reached/).waitFor();
  await page.reload();
  assert.equal(await page.getByLabel("Title").inputValue(), "A token");
});

test("les visites et les téléchargements arrivent au tableau de bord", async () => {
  const admin = await open("/admin/");
  await login(admin);
  await admin.getByRole("button", { name: "7 days" }).click();
  const views = async () => {
    await admin.reload();
    const total = admin.locator("dl > div", { hasText: "Page views" }).locator("dd").first();
    return Number((await total.textContent()).replaceAll(/\D/g, ""));
  };
  const before = await views();
  const page = await open("/downloads/");
  const link = page.getByRole("link", { name: new RegExp(FILE) });
  await page.waitForFunction(() => document.querySelector('a[href^="/api/download/"]'));
  assert.equal(await link.getAttribute("href"), `/api/download/0.1.0/${FILE}`);
  const answer = await page.evaluate(
    async (url) => (await fetch(url)).url,
    await link.getAttribute("href"),
  );
  assert.equal(new URL(answer).pathname, `/downloads/0.1.0/${FILE}`);
  // Un navigateur qui refuse le suivi n'envoie rien.
  const calls = [];
  const private_ = await open("/", { extraHTTPHeaders: { "sec-gpc": "1" } });
  await private_.addInitScript(() =>
    Object.defineProperty(navigator, "globalPrivacyControl", { value: true }),
  );
  private_.on("request", (request) => calls.push(new URL(request.url()).pathname));
  await private_.goto("/docs/requests/");
  await private_.waitForLoadState("networkidle");
  assert.ok(!calls.some((path) => path.startsWith("/api/")), calls.join());
  assert.equal((await private_.context().cookies()).length, 0);
  assert.equal(await views(), before + 1);
  await admin.getByRole("cell", { name: FILE }).first().waitFor();
});

test("la session finit, et la page reste fermée sans elle", async () => {
  const page = await open("/admin/");
  await login(page);
  const cookies = await page.context().cookies(`${running.base}/api/admin/session`);
  assert.equal(cookies.length, 1);
  assert.ok(cookies[0].httpOnly && cookies[0].secure && cookies[0].sameSite === "Strict");
  assert.equal((await page.context().cookies(`${running.base}/app/`)).length, 0);
  await page.getByRole("button", { name: "Log out everywhere" }).click();
  await page.getByRole("button", { name: "Log in" }).waitFor();
  await page.goBack().catch(() => {});
  await page.goto("/admin/?view=audit");
  await page.getByRole("button", { name: "Log in" }).waitFor();
});

test("clavier, clair et sombre, trois langues, petit écran", async () => {
  for (const [locale, colorScheme, width] of [
    ["en-US", "light", 1280],
    ["fr-FR", "dark", 1280],
    ["es-ES", "light", 420],
  ]) {
    const page = await open("/admin/", {
      locale,
      colorScheme,
      viewport: { width, height: 900 },
    });
    await accessible(page, `connexion ${locale}`);
    await login(page);
    await page.locator("figure").first().waitFor();
    await accessible(page, `tableau de bord ${locale}`);
    await page.getByRole("navigation").first().getByRole("button").nth(1).focus();
    await page.keyboard.press("Enter");
    const first = page.getByRole("checkbox").nth(1);
    await first.waitFor();
    await first.focus();
    await page.keyboard.press("Space");
    await accessible(page, `liste ${locale}`);
    await page.locator("tbody button").first().focus();
    await page.keyboard.press("Enter");
    await page.locator("article").waitFor();
    await accessible(page, `détail ${locale}`);
    const wide = await page.evaluate(() => document.documentElement.scrollWidth > innerWidth);
    assert.equal(wide, false, `défilement horizontal ${locale}`);
    const words = await page.evaluate(() => document.body.innerText);
    assert.doesNotMatch(words, /(admin|feedback)-[a-z]/, `texte manquant ${locale}`);
    await page.context().close();
  }
  for (const colorScheme of ["light", "dark"])
    for (const path of ["/feedback/", "/es/feedback/"]) {
      const page = await open(path, { colorScheme });
      await page.waitForLoadState("networkidle");
      await accessible(page, `${path} ${colorScheme}`);
    }
});

test("aucune erreur, aucun appel ailleurs, aucune entorse à la politique de sécurité", () => {
  assert.deepEqual(problems, []);
});
