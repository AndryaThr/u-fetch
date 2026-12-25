// Fluidité de la vraie application (plans 17, 18, 21, 41 et 65) : images par seconde
// pendant le défilement d'un body de 500 Mo, de 100 000 entrées d'historique, de
// 100 000 commits, puis pendant la réception de 100 000 messages WebSocket.
// Lancé par `cargo xtask bench --only ui`, après `core` qui crée les données. Écrit
// une mesure JSON par ligne, comme `bench/src/bin/measure.rs`.
import { copyFileSync, cpSync, existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { basename, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { createTestServer } from "../../../tests/server/src/server.js";
import { launch, until } from "./driver.mjs";

const [built] = process.argv.slice(2).map((path) => resolve(path));
const data = resolve(fileURLToPath(import.meta.url), "../../../../target/bench-data");
const dir = join(data, "fluidity");
const root = join(dir, "collection");

rmSync(dir, { recursive: true, force: true });
mkdirSync(join(dir, "app/data"), { recursive: true });
const app = join(dir, "app", basename(built));
copyFileSync(built, app);
writeFileSync(join(dir, "app/portable"), "");
const settings = {
  general: { language: "en" },
  history: { retentionDays: 36_500, maxEntries: 1_000_000 },
};
writeFileSync(join(dir, "app/data/settings.yaml"), JSON.stringify(settings));

const server = createTestServer();
const url = await server.listen(0, "127.0.0.1");
cpSync(join(data, "git-100000"), root, { recursive: true });
// Celui des entrées d'historique écrites par `core`.
const id = "C1";
const file = (path, text) => {
  mkdirSync(join(root, path, ".."), { recursive: true });
  writeFileSync(join(root, path), text);
};
file("ufetch.yaml", `format: 1\nid: ${id}\nname: Banc\n`);
file(".gitignore", ".ufetch/\n");
file(
  "collection/a.req.yaml",
  `format: 1\nid: A\nname: Gros body\nmethod: GET\nurl: "${url}/json/large?items=${process.env.UF_ITEMS ?? 6_000_000}"\n`,
);
file(
  "collection/b.ws.yaml",
  `format: 1\nid: B\nname: Rafale\nurl: "${url.replace("http", "ws")}/ws/flood?count=100000"\n`,
);
const history = join(data, "history-100k/local.db");
if (!existsSync(history)) throw new Error("lancer d'abord `cargo xtask bench --only core`");
mkdirSync(join(root, ".ufetch"));
copyFileSync(history, join(root, ".ufetch/local.db"));

/**
 * Images par seconde pendant `ms`, et plus longue attente entre deux images. Fait
 * défiler la plus haute zone de `scope`, vite et jusqu'en bas, puis revient.
 */
const frames = (scope, ms) =>
  new Promise((done) => {
    const hidden = (area) => area.scrollHeight - area.clientHeight;
    const area =
      scope &&
      [...document.querySelectorAll(`${scope} *`)]
        .filter((element) => /auto|scroll/.test(getComputedStyle(element).overflowY))
        .sort((a, b) => hidden(b) - hidden(a))[0];
    const range = area ? hidden(area) : 0;
    const start = performance.now();
    let [count, last, longest] = [0, start, 0];
    const next = (now) => {
      count += 1;
      longest = Math.max(longest, now - last);
      last = now;
      const at = (now - start) / ms;
      if (at >= 1) done({ fps: (count * 1_000) / (now - start), longest, range });
      else {
        if (area) area.scrollTop = range * (at < 0.5 ? at * 2 : 2 - at * 2);
        requestAnimationFrame(next);
      }
    };
    requestAnimationFrame(next);
  });

const window = await launch(app, dir);
const measure = async (name, scope, ms = 4_000) => {
  const found = await window.evaluate(frames, scope, ms);
  console.error(`${name} : ${JSON.stringify(found)}`);
  if (scope && !found.range) throw new Error(`${name} : rien ne défile`);
  console.log(JSON.stringify({ name: `ui/${name}`, value: found.fps, unit: "fps" }));
};
try {
  await window.find("button", "New collection");
  // L'ajout passe par le dialogue du système : appeler la commande qu'il sert.
  await window.evaluate(
    (path) => globalThis.__TAURI_INTERNALS__.invoke("collection_add", { path }),
    root,
  );
  await window.evaluate(() => location.reload());
  await window.click("button", "Banc", { exact: false });
  await window.click("treeitem", "Gros body", { exact: false });
  await window.click("button", "Send");
  await window.see("200 OK", 180_000);
  await window.see('"name": "Item 1"', 60_000);
  await measure("body_500mb", "[role=tabpanel]");

  await window.click("button", "History");
  await window.see("api.exemple.test");
  await measure("history_100k", "[role=dialog]");
  await window.press("Escape");

  await window.click("button", "Git");
  await window.click("tab", "History");
  await until("commits", () =>
    window.evaluate(() => document.querySelectorAll("[role=dialog] svg circle").length > 5),
  );
  await measure("git_100k", "[role=dialog]");
  await window.press("Escape");

  await window.click("treeitem", "Rafale", { exact: false });
  await window.click("button", "Connect");
  await measure("flood_100k_messages", undefined, 8_000);
} catch (error) {
  writeFileSync(join(data, "fluidity.png"), await window.screenshot().catch(() => ""));
  throw error;
} finally {
  await window.close();
  await server.close();
}
