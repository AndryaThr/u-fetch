// Critères du plan 85 : git pose ses questions dans l'application, et n'attend jamais
// une réponse que personne ne voit.
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { erase, temporary, world } from "./harness.mjs";
import { gitServer } from "./servers.mjs";

const SECRET = "jeton-de-la-forge";

let w;
let forge;
let own;

before(async () => {
  own = temporary();
  // Ni la configuration git ni le gestionnaire d'identifiants de l'utilisateur.
  const config = join(own, "gitconfig");
  writeFileSync(config, "[user]\n  name = Ada\n  email = ada@example.com\n");
  Object.assign(process.env, { GIT_CONFIG_GLOBAL: config, GIT_CONFIG_NOSYSTEM: "1" });
  const git = (cwd, ...args) => {
    const done = spawnSync("git", args, { cwd, encoding: "utf8" });
    assert.equal(done.status, 0, done.stderr);
  };
  const seed = join(own, "seed");
  mkdirSync(join(seed, "collection"), { recursive: true });
  writeFileSync(join(seed, "ufetch.yaml"), "format: 1\nid: C1\nname: Shop\n");
  git(seed, "init", "--quiet", "--initial-branch=main");
  git(seed, "add", "--all");
  git(seed, "commit", "-qm", "init");
  git(own, "clone", "--quiet", "--bare", "seed", "shop.git");
  forge = await gitServer(own, "ada", SECRET);
  w = await world();
  await w.page.goto(w.agent.link);
});

after(async () => {
  await w?.close();
  await forge?.close();
  erase(own);
});

test("le compte d'un dépôt se demande dans l'application ; annuler arrête git", async () => {
  const { page, dir } = w;
  await page.getByRole("button", { name: "Clone" }).click();
  const clone = page.getByRole("dialog").first();
  await clone.locator("input").first().fill(`http://127.0.0.1:${forge.port}/shop.git`);
  await clone.locator("input").nth(1).fill(join(dir, "work"));
  const submit = clone.getByRole("button", { name: "Clone" });

  await submit.click();
  const question = page.getByRole("dialog", { name: "Sign in to the repository" });
  await question.getByLabel("User name").waitFor();
  await question.getByText(`http://127.0.0.1:${forge.port}/shop.git`).waitFor();
  await question.getByRole("button", { name: "Cancel" }).click();
  await clone.getByRole("alert").filter({ hasText: "Cancelled" }).waitFor();
  assert.ok(!existsSync(join(dir, "work", "shop")));

  // Un refus se dit clairement, et on peut réessayer.
  for (const password of ["faux", SECRET]) {
    await submit.click();
    await question.getByLabel("User name").fill("ada");
    await page.keyboard.press("Enter");
    await question.getByLabel("Password or access token").fill(password);
    await page.keyboard.press("Enter");
    if (password !== SECRET)
      await clone.getByRole("alert").filter({ hasText: "did not let git in" }).waitFor();
  }
  await page.getByText("Shop", { exact: true }).first().waitFor();
  assert.ok(existsSync(join(dir, "work", "shop", "ufetch.yaml")));
});
