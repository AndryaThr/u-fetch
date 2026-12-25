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

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../../..");
const exe = process.platform === "win32" ? ".exe" : "";
const ufetch = process.env.UFETCH ?? join(root, `target/debug/ufetch${exe}`);

async function launch() {
  for (const channel of ["chrome", "msedge", "chromium"]) {
    try {
      return await chromium.launch({ headless: true, channel });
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

export async function world() {
  const dir = mkdtempSync(join(tmpdir(), "u-fetch-e2e-"));
  const app = join(dir, "app");
  mkdirSync(app);
  writeFileSync(join(app, "portable"), "");
  const copy = join(app, basename(ufetch));
  copyFileSync(ufetch, copy);
  const agent = await start(copy, ["serve", "--port", "0", "--output-format", "jsonl"], {
    cwd: dir,
  });
  const browser = await launch();
  const context = await browser.newContext({ locale: "fr-FR", acceptDownloads: true });
  const page = await context.newPage();
  page.setDefaultTimeout(15_000);
  const problems = [];
  const hosts = new Set();
  page.on("request", (request) => {
    const { protocol, host } = new URL(request.url());
    if (protocol.startsWith("http")) hosts.add(host);
  });
  page.on("pageerror", (error) => problems.push(`exception : ${error.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(`console : ${message.text()}`);
  });
  return {
    dir,
    root,
    agent: agent.shown,
    context,
    page,
    problems,
    hosts,
    stopAgent: () => agent.child.kill(),
    async close() {
      await browser.close();
      if (agent.child.exitCode === null && agent.child.signalCode === null) {
        const over = once(agent.child, "exit");
        agent.child.kill();
        await over;
      }
      rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    },
  };
}
