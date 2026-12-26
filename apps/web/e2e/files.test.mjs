// Critères du plan 82 : gros fichiers, réceptions coupées et flux sans fin, dans le
// navigateur seul puis par un relais. `UF_BIG` : taille du gros fichier, en octets.
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { spawn } from "node:child_process";
import { createReadStream, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { piece } from "../../../tests/server/src/routes/files.js";
import { enter, erase, root, serve, stop, temporary, visit } from "./harness.mjs";
import { hosting } from "./servers.mjs";

const BIG = Number(process.env.UF_BIG ?? 130 * 1024 * 1024);
const TOKEN = "un-jeton-assez-long-pour-ada";

let dir;
let site;
let backend;
let relay;
let w;

/** Backend de test, ouvert aux pages de cette machine. */
async function start() {
  const child = spawn(process.execPath, [join(root, "tests/server/src/index.js")], {
    env: { ...process.env, PORT: "0", CORS: "1" },
    stdio: ["ignore", "pipe", "inherit"],
  });
  const line = await new Promise((resolve) => child.stdout.once("data", (d) => resolve(String(d))));
  return { child, port: Number(/:(\d+)/.exec(line)[1]) };
}

before(async () => {
  dir = temporary();
  site = await hosting(join(root, "apps/web/dist"), "/app/");
  backend = await start();
  writeFileSync(join(dir, "team.txt"), `ada ${TOKEN}\n`);
  relay = await serve(dir, [
    "--relay",
    "--host=127.0.0.1",
    "--tokens=team.txt",
    `--allowed-hosts=localhost.:${backend.port}`,
  ]);
  w = await visit(dir, "en-US");
});

after(async () => {
  await w?.context.close();
  await site?.close();
  backend?.child.kill();
  if (relay) await stop(relay.child);
  erase(dir);
});

async function open(address) {
  const { page } = w;
  await page.goto(address);
  await enter(page);
  await page.getByRole("button", { name: "New collection" }).first().click();
  const dialog = page.getByRole("dialog");
  await dialog.locator("input").first().fill("Files");
  await dialog.getByRole("button", { name: "Browse…" }).click();
  await page.getByRole("button", { name: "In the browser" }).click();
  await page.getByLabel("Folder name").fill("work");
  await page.keyboard.press("Enter");
  await dialog.getByRole("button", { name: "Create" }).click();
  await page.getByText("/collections/work/files").first().waitFor();
  await page.getByRole("button", { name: "New request" }).click();
  await page.getByRole("menuitem", { name: "New request" }).click();
  const name = page.getByRole("tree").getByRole("textbox");
  await name.press("Enter");
  await name.waitFor({ state: "detached" });
  await page.getByRole("treeitem").last().click();
}

async function send(path, host = "127.0.0.1") {
  const { page } = w;
  await page.getByLabel("URL", { exact: true }).fill(`http://${host}:${backend.port}${path}`);
  await page.getByRole("button", { name: "Send", exact: true }).click();
}

const button = (name) => w.page.getByRole("button", { name, exact: true });

/** Empreinte d'un fichier, lu par morceaux. */
async function hash(path) {
  const sum = createHash("sha256");
  for await (const chunk of createReadStream(path)) sum.update(chunk);
  return sum.digest("hex");
}

function expected(size) {
  const sum = createHash("sha256");
  for (let at = 0; at < size; at += 1 << 20) sum.update(piece(at, Math.min(at + (1 << 20), size)));
  return sum.digest("hex");
}

async function saveBig(host) {
  const { page } = w;
  await send(`/file/${BIG}?name=big.iso`, host);
  const alert = page.getByRole("alert").filter({ hasText: "This file is large" });
  await alert.getByText("big.iso").waitFor();
  await alert.getByText("Free space in the browser").waitFor();
  const [download] = await Promise.all([
    page.waitForEvent("download", { timeout: 600_000 }),
    alert.getByRole("button", { name: "Save to a file" }).click(),
  ]);
  assert.equal(download.suggestedFilename(), "big.iso");
  const path = await download.path();
  assert.equal(statSync(path).size, BIG);
  assert.equal(await hash(path), expected(BIG));
  await page.getByText("Saved to a file").waitFor();
  await download.delete();
}

test("un gros fichier attend un accord, puis s'enregistre intact", async () => {
  await open(`http://127.0.0.1:${site.port}/app/`);
  await saveBig();
});

test("un fichier coupé reste, et sa suite s'ajoute", async () => {
  const { page } = w;
  await send("/file/5000000?cut=2000000&name=cut.bin");
  await page.getByText("Incomplete response.").waitFor();
  await button("Resume").click();
  await page.getByText("206", { exact: false }).first().waitFor();
  await page.getByText("Incomplete response.").waitFor({ state: "detached" });
  await page.getByRole("tab", { name: "Pretty" }).click();
  const [download] = await Promise.all([page.waitForEvent("download"), button("Save").click()]);
  assert.equal(await hash(await download.path()), expected(5_000_000));
});

test("sans reprise possible, tout est reçu de nouveau et l'interface le dit", async () => {
  const { page } = w;
  // Le navigateur ne sait pas vérifier une suite sans `ETag` : elle n'est pas proposée.
  await send("/file/5000000?cut=2000000&ranges=0");
  await page.getByText(/does not allow the rest/).waitFor();
  assert.equal(await button("Resume").count(), 0);
});

test("un texte sans fin se lit pendant qu'il arrive, et s'arrête", async () => {
  const { page } = w;
  await send("/endless?every=50");
  await page
    .getByRole("region", { name: "Text received so far" })
    .getByText(/ligne 5, été/)
    .waitFor();
  await button("Cancel").click();
  await page.getByText("Stopped before the end.").waitFor();
  await page.getByRole("tab", { name: "Raw" }).click();
  await page.getByText("ligne 1, été").waitFor();
});

test("un PDF et une image s'affichent, un binaire se parcourt en entier", async () => {
  const { page } = w;
  await send("/pdf");
  const first = page.getByRole("img", { name: "Page 1" });
  await first.waitFor();
  await page.waitForFunction(() => {
    const canvas = document.querySelector('canvas[aria-label="Page 1"]');
    if (!canvas?.width) return false;
    const { data } = canvas.getContext("2d").getImageData(0, 0, canvas.width, canvas.height);
    return data.some((value, i) => i % 4 === 0 && value < 128 && data[i + 3] > 0);
  });
  await send("/image/png");
  await page.getByText("1 × 1").waitFor();
  await send("/file/3000000?name=a.bin");
  await page.getByText("a.bin", { exact: true }).waitFor();
  await page.getByRole("tab", { name: "Hex" }).click();
  const dump = page.getByRole("region", { name: "Hex" });
  await dump.getByText(/^00000000 {2}00 00 00 00 ff ff ff ff/).waitFor();
  await dump.evaluate((node) => node.scrollTo(0, node.scrollHeight));
  await dump.getByText(/^002dc6b0/).waitFor();
});

test("par un relais, rien n'est gardé en route", async () => {
  await open(`http://127.0.0.1:${relay.shown.port}/#relay=${TOKEN}`);
  await saveBig("localhost.");
  await send("/file/5000000?cut=2000000&name=cut.bin", "localhost.");
  await w.page.getByText("Incomplete response.").waitFor();
});

test("aucune erreur dans la console", () => {
  assert.deepEqual(
    w.problems.filter(
      (problem) => !/ERR_(CONTENT_LENGTH_MISMATCH|INCOMPLETE_CHUNKED)/.test(problem),
    ),
    [],
  );
});
