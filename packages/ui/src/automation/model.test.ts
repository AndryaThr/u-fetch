import { describe, expect, it } from "vitest";
import type { RequestDraft } from "../request/model";
import {
  applyPatch,
  diffRequest,
  leavesOf,
  moveTo,
  parseDelay,
  parseStatuses,
  renameStep,
  uniqueId,
  type AutomationDraft,
} from "./model";

const base: RequestDraft = {
  format: 1,
  id: "R1",
  name: "Echo",
  method: "GET",
  url: "/a",
  params: [
    { name: "tag", value: "a" },
    { name: "page", value: "1" },
    { name: "tag", value: "b" },
  ],
  body: { type: "json", content: "{}" },
  settings: { timeoutMs: 5, verifyTls: false },
};
const change = (next: Partial<RequestDraft>) => {
  const wanted = { ...base, ...next };
  const patch = diffRequest(base, wanted);
  return { patch, result: patch ? applyPatch(base, patch) : base, wanted };
};

describe("override d'une étape", () => {
  it("ne contient que ce qui change et redonne la requête voulue", () => {
    expect(diffRequest(base, structuredClone(base))).toBeUndefined();
    const { patch, result, wanted } = change({
      method: "PUT",
      params: [
        { name: "tag", value: "a" },
        { name: "page", value: "1" },
        { name: "tag", value: "c" },
        { name: "size", value: "5" },
      ],
      settings: { verifyTls: false },
    });
    expect(patch).toEqual({
      method: "PUT",
      params: [{ name: "tag" }, { name: "tag", value: "c" }, { name: "size", value: "5" }],
      settings: { timeoutMs: null },
    });
    expect(result).toEqual(wanted);
  });

  it("change de type de body sans garder l'ancien contenu", () => {
    const { result, wanted } = change({
      body: { type: "form", fields: [{ name: "f", value: "1" }] },
    });
    expect(result).toEqual(wanted);
    expect(change({ body: undefined }).patch).toEqual({ body: null });
  });

  it("désactive une ligne retirée et ignore le nom et l'identifiant", () => {
    expect(change({ params: base.params!.slice(0, 1) }).patch).toEqual({
      params: [{ name: "tag" }, { name: "tag", enabled: false }, { name: "page", enabled: false }],
    });
    expect(change({ id: "R2", name: "Autre" }).patch).toBeUndefined();
  });
});

describe("automatisation", () => {
  const draft: AutomationDraft = {
    format: 1,
    id: "A",
    name: "Auto",
    steps: [
      { id: "login", request: "R1" },
      { id: "login-2", request: "R1" },
      {
        id: "list",
        http: { url: "/{{steps.login.token}}/{{steps.login-2.token}}" },
        reauth: { rerun: "login" },
      },
    ],
  };

  it("renomme une étape partout où elle est citée", () => {
    const next = renameStep(draft, "login", "auth");
    expect(next.steps.map((s) => s.id)).toEqual(["auth", "login-2", "list"]);
    expect(next.steps[2]).toMatchObject({
      http: { url: "/{{steps.auth.token}}/{{steps.login-2.token}}" },
      reauth: { rerun: "auth" },
    });
  });

  it("déplace, nomme et lit les saisies", () => {
    expect(moveTo(["a", "b", "c"], 0, 3)).toEqual(["b", "c", "a"]);
    expect(moveTo(["a", "b", "c"], 2, 0)).toEqual(["c", "a", "b"]);
    expect(uniqueId("Créer un jeton", ["Creer-un-jeton"], "step")).toBe("Creer-un-jeton-2");
    expect(uniqueId("…", [], "step")).toBe("step");
    expect(parseDelay("500 - 900")).toEqual({ min: 500, max: 900 });
    expect(parseDelay("2000")).toBe(2000);
    expect(parseDelay("abc")).toBeUndefined();
    expect(parseStatuses("401, 403 x")).toEqual([401, 403]);
  });

  it("donne le JSONPath de chaque valeur", () => {
    expect(leavesOf({ items: [{ id: 1 }], "x-y": { "it's": null } })).toEqual([
      { path: "$.items[0].id", key: "id", value: "1" },
      { path: "$['x-y']['it\\'s']", key: "it's", value: "null" },
    ]);
  });
});
