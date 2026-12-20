import assert from "node:assert/strict";
import { rmSync, mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import test from "node:test";
import { contentFiles } from "./build.mjs";
import { verifyDist } from "./verify.mjs";

test("le contenu a la même arborescence dans les trois langues", () => {
  const reference = contentFiles("en");
  assert.ok(reference.length >= 5);
  assert.deepEqual(contentFiles("fr"), reference);
  assert.deepEqual(contentFiles("es"), reference);
});

test("verifyDist refuse un fichier clé manquant", () => {
  const dir = join(tmpdir(), `uf-docs-${process.pid}`);
  rmSync(dir, { recursive: true, force: true });
  mkdirSync(dir, { recursive: true });
  assert.throws(() => verifyDist(dir, process.cwd()), /fichiers manquants/);
  rmSync(dir, { recursive: true, force: true });
});
