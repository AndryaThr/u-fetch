import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { verifyDist } from "./verify.mjs";

test("verifyDist refuse un fichier clé manquant", () => {
  const dir = mkdtempSync(join(tmpdir(), "uf-docs-"));
  assert.throws(() => verifyDist(dir, process.cwd()), /fichiers manquants/);
  rmSync(dir, { recursive: true, force: true });
});
