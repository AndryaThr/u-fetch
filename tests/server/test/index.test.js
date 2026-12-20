import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { once } from "node:events";
import { describe, it } from "node:test";

const entry = new URL("../src/index.js", import.meta.url);

describe("index.js", () => {
  it("affiche l'URL en première ligne et lit la configuration de l'environnement", async () => {
    const child = spawn(process.execPath, [entry.pathname.replace(/^\/(\w:)/, "$1")], {
      env: { ...process.env, PORT: "0", PRODUCT_COUNT: "42" },
    });
    try {
      const [line] = await once(child.stdout, "data");
      const url = /http:\/\/\S+/.exec(line.toString())[0];
      const config = await (await fetch(`${url}/__admin/config`)).json();
      assert.equal(config.productCount, 42);
    } finally {
      child.kill();
    }
  });

  it("refuse une configuration invalide", async () => {
    const child = spawn(process.execPath, [entry.pathname.replace(/^\/(\w:)/, "$1")], {
      env: { ...process.env, PORT: "0", FAIL_RATE: "3" },
    });
    const [code] = await once(child, "exit");
    assert.equal(code, 2);
  });
});
