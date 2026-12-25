// Parcours dans un navigateur sans fenêtre, contre un vrai `ufetch serve` isolé
// dans une copie portable. Binaire : UFETCH, sinon target/debug/ufetch.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { chromium } from "playwright-core";

export const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const exe = process.platform === "win32" ? ".exe" : "";
const ufetch = process.env.UFETCH ?? join(root, `target/debug/ufetch${exe}`);

/** Profil gardé dans `dir` : le stockage privé du navigateur s'y trouve. */
async function launch(dir, locale) {
  for (const channel of ["chrome", "msedge", "chromium"]) {
    try {
      return await chromium.launchPersistentContext(join(dir, "browser"), {
        headless: true,
        channel,
        locale,
        acceptDownloads: true,
      });
    } catch (error) {
      if (!/is not found|doesn't exist/.test(error.message)) throw error;
    }
  }
  throw new Error("aucun navigateur installé");
}

/** Lance un programme et rend la première ligne JSON qu'il écrit. */
async function start(command, args, options) {
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "inherit"], ...options });
  for await (const line of createInterface({ input: child.stdout })) {
    if (line.startsWith("{")) return { child, shown: JSON.parse(line) };
  }
  throw new Error(`${command} s'est arrêté`);
}

/** Copie portable de `ufetch` : ses données restent dans `dir`. */
export function portable(dir) {
  const app = join(dir, "app");
  mkdirSync(app);
  writeFileSync(join(app, "portable"), "");
  const copy = join(app, basename(ufetch));
  copyFileSync(ufetch, copy);
  return copy;
}

/** `ufetch serve` dans une copie portable. */
export async function serve(dir, args = []) {
  return start(portable(dir), ["serve", "--port", "0", "--output-format", "jsonl", ...args], {
    cwd: dir,
  });
}

/** Page dans un navigateur neuf, qui note les erreurs et les hôtes contactés. */
export async function visit(dir, locale) {
  const context = await launch(dir, locale);
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  const problems = [];
  const hosts = new Set();
  // Au niveau du contexte : les workers comptent aussi.
  context.on("request", (request) => {
    const { protocol, host } = new URL(request.url());
    if (protocol.startsWith("http")) hosts.add(host);
  });
  page.on("pageerror", (error) => problems.push(`exception : ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(`console : ${message.text()}`);
  });
  return { context, page, problems, hosts };
}

/** Accepte la notice de la première visite, sans agent. */
export const enter = (page) =>
  page
    .getByRole("dialog")
    .getByRole("button", { name: /^(Open|Ouvrir) u-fetch$/ })
    .click();

export const temporary = () => mkdtempSync(join(tmpdir(), "u-fetch-e2e-"));

export async function stop(child) {
  if (child.exitCode !== null || child.signalCode !== null) return;
  const over = once(child, "exit");
  child.kill();
  await over;
}

export const erase = (dir) =>
  rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });

export async function world() {
  const dir = temporary();
  const agent = await serve(dir);
  const browser = await visit(dir, "fr-FR");
  return {
    dir,
    root,
    agent: agent.shown,
    ...browser,
    stopAgent: () => agent.child.kill(),
    async close() {
      await browser.context.close();
      await stop(agent.child);
      erase(dir);
    },
  };
}
