import { describe, expect, it } from "vitest";
import type { RequestDraft } from "../request/model";
import {
  applyPatch,
  diffRequest,
  leavesOf,
  copyStep,
  flatten,
  formatList,
  moveStep,
  parseDelay,
  parseList,
  parseStatuses,
  renameStep,
  uniqueId,
  type AutomationDraft,
  type StepDraft,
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

const nested: StepDraft[] = [
  { id: "a", request: "R" },
  {
    id: "g",
    loop: { times: 2 },
    group: {
      steps: [
        { id: "b", request: "R" },
        { id: "c", request: "R", with: { v: "{{steps.b.x}}{{steps.a.x}}" } },
      ],
    },
  },
  { id: "d", request: "R", with: { v: "{{steps.g.iterations[0].b.x}}{{steps.b.x}}" } },
];

describe("groupes et boucles", () => {
  it("copie et renomme les étapes d'un groupe avec leurs références", () => {
    const copy = copyStep(nested[1]!, ["a", "g", "b", "c", "d"]);
    expect(flatten([copy]).map((p) => [p.step.id, p.parent])).toEqual([
      ["g-2", undefined],
      ["b-2", "g-2"],
      ["c-2", "g-2"],
    ]);
    expect(copy.group?.steps?.[1]?.with).toEqual({ v: "{{steps.b-2.x}}{{steps.a.x}}" });
    const draft = { format: 1, id: "A", name: "A", steps: nested };
    const renamed = renameStep(draft, "b", "z").steps;
    expect(flatten(renamed).map((p) => p.step.id)).toEqual(["a", "g", "z", "c", "d"]);
    expect(renamed[2]?.with).toEqual({ v: "{{steps.g.iterations[0].b.x}}{{steps.z.x}}" });
  });

  it("lit et écrit une liste à la main", () => {
    expect(parseList("fr, en ,, es")).toEqual(["fr", "en", "es"]);
    expect(parseList('["a,b", {"id":1}]')).toEqual(["a,b", { id: 1 }]);
    expect(parseList("[1,")).toBeUndefined();
    for (const list of [["fr", "en"], ["a,b"], [""], ["[x"], [{ id: 1 }], []]) {
      expect(parseList(formatList(list))).toEqual(list);
    }
  });
});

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
    const shape = (list: StepDraft[]): unknown[] =>
      list.map((s) => (s.group ? { [s.id]: shape(s.group.steps ?? []) } : s.id));
    const move = (...to: [string, string | undefined, number]) => shape(moveStep(nested, ...to));
    expect(move("a", undefined, 3)).toEqual([{ g: ["b", "c"] }, "d", "a"]);
    expect(move("d", undefined, 0)).toEqual(["d", "a", { g: ["b", "c"] }]);
    expect(move("a", "g", 1)).toEqual([{ g: ["b", "a", "c"] }, "d"]);
    expect(move("b", "g", 2)).toEqual(["a", { g: ["c", "b"] }, "d"]);
    expect(move("b", undefined, 1)).toEqual(["a", "b", { g: ["c"] }, "d"]);
    // Un groupe n'entre pas en lui-même.
    expect(move("g", "g", 0)).toEqual(["a", { g: ["b", "c"] }, "d"]);
    expect(uniqueId("Créer un jeton", ["Creer-un-jeton"], "step")).toBe("Creer-un-jeton-2");
    expect(uniqueId("…", [], "step")).toBe("step");
    expect(parseDelay("500 - 900")).toEqual({ min: 500, max: 900 });
    expect(parseDelay("2000")).toBe(2000);
    expect(parseDelay("abc")).toBeUndefined();
    expect(parseStatuses("401, 403 x")).toEqual([401, 403]);
  });

  it("voit les étapes des branches et des parallèles", () => {
    const flow: StepDraft[] = [
      { id: "a", request: "R" },
      {
        id: "b",
        branch: [
          { when: "{{ true }}", steps: [{ id: "c", request: "R" }] },
          { else: true, steps: [{ id: "d", request: "R" }] },
        ],
      },
      {
        id: "e",
        parallel: [{ steps: [{ id: "f", request: "R" }] }, { steps: [{ id: "g", request: "R" }] }],
        join: "any",
      },
    ];
    expect(flatten(flow).map((p) => [p.step.id, p.parent])).toEqual([
      ["a", undefined],
      ["b", undefined],
      ["c", "b#branch0"],
      ["d", "b#branch1"],
      ["e", undefined],
      ["f", "e#parallel0"],
      ["g", "e#parallel1"],
    ]);
    const draft: AutomationDraft = { format: 1, id: "A", name: "A", steps: flow };
    expect(renameStep(draft, "c", "z").steps[1]?.branch?.[0]?.steps?.[0]?.id).toBe("z");
    const moved = moveStep(flow, "a", "b#branch0", 0);
    expect(moved.find((s) => s.id === "b")?.branch?.[0]?.steps?.map((s) => s.id)).toEqual([
      "a",
      "c",
    ]);
    // Une branche n'entre pas dans sa propre branche.
    expect(moveStep(flow, "b", "b#branch0", 0)).toEqual(flow);
  });

  it("donne le JSONPath de chaque valeur", () => {
    expect(leavesOf({ items: [{ id: 1 }], "x-y": { "it's": null } })).toEqual([
      { path: "$.items[0].id", key: "id", value: "1" },
      { path: "$['x-y']['it\\'s']", key: "it's", value: "null" },
    ]);
  });
});
