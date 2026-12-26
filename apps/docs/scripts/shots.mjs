// Captures de l'accueil : `yarn workspace @u-fetch/docs shots [langue…]`. L'application
// réelle, servie par `ufetch serve` dans un navigateur sans fenêtre, ouvre les collections
// d'`examples/demo` contre le serveur de test. Rien ne vient de l'ordinateur : ni données,
// ni identité git. Il faut `yarn web:build` puis `cargo build -p ufetch`.
import { execFileSync, spawn } from "node:child_process";
import { cpSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { erase, root, serve, stop, temporary, visit } from "../../web/e2e/harness.mjs";
import { NAMES } from "./shots-names.mjs";

const MEDIA = join(dirname(fileURLToPath(import.meta.url)), "..", "media");
const SIZE = { width: 1440, height: 900 };
/** Loin des ports de `yarn demo` (4010 et suivants), qui peut déjà tourner. */
const PORT = 4710;
const LOCALES = { en: "en-US", fr: "fr-FR", es: "es-ES" };

/** Textes de l'interface, lus dans les fichiers de traduction. */
function texts(lang) {
  const dir = join(root, "locales", lang);
  const all = readdirSync(dir)
    .filter((file) => file.endsWith(".ftl"))
    .map((file) => readFileSync(join(dir, file), "utf8"))
    .join("\n");
  return (key) => {
    const found = new RegExp(`^${key} = (.+)$`, "m").exec(all);
    if (!found) throw new Error(`texte inconnu : ${key}`);
    return found[1].trim();
  };
}

/** Copie une collection en traduisant les noms visibles ; les fichiers gardent leur nom. */
function copy(name, to, lang) {
  cpSync(join(root, "examples/demo", name), to, {
    recursive: true,
    filter: (path) => basename(path) !== ".ufetch",
  });
  for (const file of readdirSync(to, { recursive: true })) {
    if (!file.endsWith(".yaml")) continue;
    const path = join(to, file);
    const text = readFileSync(path, "utf8").replaceAll(
      /^(\s*(?:- )?name: )(?:\d+\. )?(.+)$/gm,
      (_, before, label) => before + (NAMES[label]?.[lang] ?? label),
    );
    const local = text.replaceAll(/\b40([12]\d)\b/g, (_, port) => String(PORT - 10 + Number(port)));
    writeFileSync(path, basename(dirname(path)) === "environments" ? local : text);
  }
}

/** Un dépôt avec un peu d'histoire, une branche et des changements à relire. */
function history(dir, lang) {
  const git = (...args) =>
    execFileSync(
      "git",
      ["-c", "user.name=Ada", "-c", "user.email=ada@example.com", "-c", "commit.gpgsign=false"]
        .concat(["-c", "core.autocrlf=false", "-c", "core.hooksPath=/dev/null"])
        .concat(args),
      { cwd: dir, stdio: "ignore" },
    );
  const commits = NAMES.commits[lang];
  git("init", "-b", "main");
  for (const [message, ...paths] of [
    [commits[0], "ufetch.yaml", ".gitignore", "environments", "collection/_folder.yaml"],
    [commits[1], "collection/produits"],
    [commits[2], "collection/paginations", "collection/mesure", "collection/taches-longues"],
    [commits[3], "."],
  ]) {
    git("add", ...paths);
    git("commit", "-m", message);
  }
  git("switch", "-c", NAMES.branch[lang]);
  const change = (file, from, to) => {
    const path = join(dir, "collection/produits", file);
    const text = readFileSync(path, "utf8");
    if (!text.includes(from)) throw new Error(`${file} : « ${from} » absent`);
    writeFileSync(path, text.replace(from, to));
  };
  change("remplacer-le-produit.req.yaml", "order: a5", "order: a5\ndocs: Idempotent.");
  change("creer-un-produit.req.yaml", '"price": 49.9', '"price": 59.9');
}

async function shoot(lang) {
  const t = texts(lang);
  const n = (label) => NAMES[label]?.[lang] ?? label;
  const dir = temporary();
  const agent = await serve(dir);
  const app = join(dir, "app", process.platform === "win32" ? "ufetch.exe" : "ufetch");
  const cli = (...args) => execFileSync(app, args, { cwd: dir, stdio: "ignore" });
  const { context, page, problems } = await visit(dir, LOCALES[lang]);
  const out = join(MEDIA, lang);
  mkdirSync(out, { recursive: true });
  const cdp = await context.newCDPSession(page);
  /** Les deux modes : l'application suit celui du système. */
  const save = async (name) => {
    await page.mouse.move(SIZE.width - 2, SIZE.height - 2);
    for (const colorScheme of ["light", "dark"]) {
      await page.emulateMedia({ colorScheme, reducedMotion: "reduce" });
      await page.waitForTimeout(500);
      const { data } = await cdp.send("Page.captureScreenshot", { format: "webp", quality: 82 });
      writeFileSync(join(out, `${name}-${colorScheme}.webp`), Buffer.from(data, "base64"));
    }
  };
  const button = (key) => page.getByRole("button", { name: t(key), exact: true }).first();
  const item = (label) => page.getByRole("tree").getByText(n(label), { exact: true }).first();
  const open = async (label) => {
    await page.goto(agent.shown.link);
    await page.locator("nav button").nth(1).click();
    await page.getByText(n(label), { exact: true }).first().dblclick();
    await page.getByRole("treeitem").first().waitFor();
  };
  try {
    for (const name of ["catalogue", "temps-reel"]) {
      copy(name, join(dir, name), lang);
      if (name === "catalogue") history(join(dir, name), lang);
      cli("collections", "add", join(dir, name));
      cli("collections", "trust", join(dir, name));
    }
    cli("settings", "set", "general.language", lang);
    cli("settings", "set", "general.theme", "system");
    await page.setViewportSize(SIZE);
    const steps = { page, t, n, button, item, open, save, dir };
    const { default: scenes } = await import("./shots-scenes.mjs");
    await scenes(steps);
  } catch (error) {
    await page.screenshot({ path: join(root, "target", "shots-error.png") });
    throw error;
  } finally {
    if (problems.length > 0) console.log(problems.join("\n"));
    await context.close();
    await stop(agent.child);
    erase(dir);
  }
}

const ports = Object.fromEntries(
  // Même ordre que `tests/server/src/demo.js`.
  ["PORT", "HTTPS_PORT", "MTLS_PORT", "EXPIRED_PORT", "SELFSIGNED_PORT", "GRPC_PORT"]
    .concat(["GRPCS_PORT", "MQTT_PORT", "MQTTS_PORT", "MQTTWS_PORT", "PROXY_PORT"])
    .map((name, index) => [name, String(PORT + index)]),
);
const demo = spawn(process.execPath, [join(root, "tests/server/src/index.js")], {
  env: { ...process.env, CORS: "1", ...ports },
  stdio: ["ignore", "pipe", "inherit"],
});
await new Promise((ready, fail) => {
  demo.stdout.once("data", ready);
  demo.once("exit", () => fail(new Error("le serveur de test ne démarre pas (ports pris ?)")));
});
try {
  const asked = process.argv.slice(2);
  for (const lang of asked.length > 0 ? asked : Object.keys(LOCALES)) await shoot(lang);
  writeFileSync(join(MEDIA, "size.json"), `${JSON.stringify(SIZE)}\n`);
} finally {
  await stop(demo);
}
