import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { AutoEvent, AutomationReport, StepResult } from "../bindings";
import { axeViolations, entry, fakeTrees } from "../testing";
import { file, getUser, health, setup, stubLayout, users } from "../testApp";
import type { Transport } from "../transport";
import { REQUEST_MIME } from "../tree/TreePane";
import type { AutomationDraft, StepDraft } from "./model";

stubLayout();

const auto = entry("automation", "Nightly", null, {
  path: "automations/nightly.auto.yaml",
  method: null,
  url: null,
});
const draft = (steps: StepDraft[], extra: Partial<AutomationDraft> = {}): AutomationDraft => ({
  format: 1,
  id: auto.id,
  name: "Nightly",
  steps,
  ...extra,
});

async function openAutomation(initial: AutomationDraft, overrides: Partial<Transport> = {}) {
  let saved = initial;
  const trees = fakeTrees({ C1: [users, getUser, health, auto] });
  const context = setup({
    ...trees.transport,
    automationRead: async () => structuredClone(initial) as never,
    automationSave: async (_collection, _path, value) => {
      saved = value as unknown as AutomationDraft;
      return null;
    },
    ...overrides,
  });
  const { user } = context;
  await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  await user.click(within(tree).getByRole("treeitem", { name: /Nightly/ }));
  await screen.findByRole("heading", { name: "Nightly" });
  return { ...context, saved: () => saved };
}
const list = () => screen.getByRole("list", { name: "Steps" });
const choose = (step: string) =>
  within(list()).getByRole("button", { name: new RegExp(`^\\d+.*${step}`) });

const result = (step: string, extra: Partial<StepResult> = {}): StepResult => ({
  step,
  name: step,
  state: "passed",
  status: 200,
  durationMs: 12,
  attempts: 1,
  rerun: false,
  extracts: [],
  tests: [],
  error: null,
  ...extra,
});
const report = (steps: StepResult[], runId = "RUN"): AutomationReport => ({
  runId,
  automationId: auto.id,
  name: "Nightly",
  startedAt: 0,
  durationMs: 1500,
  outcome: "passed",
  steps,
});

describe("éditeur d'automatisation", () => {
  it("ajoute une requête par le sélecteur et par dépôt depuis l'arbre", async () => {
    const { user, saved } = await openAutomation(draft([]));
    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.click(await screen.findByRole("menuitem", { name: /from the collection/ }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("button", { name: /Health/ }));
    await waitFor(() => expect(saved().steps).toEqual([{ id: "Health", request: health.id }]));

    fireEvent.drop(within(list()).getByRole("listitem"), {
      dataTransfer: {
        types: [REQUEST_MIME],
        getData: (type: string) => (type === REQUEST_MIME ? getUser.id : ""),
      },
    });
    await waitFor(() => expect(saved().steps.map((s) => s.id)).toEqual(["Get-user", "Health"]));
  });

  it("n'enregistre que les champs modifiés de la requête référencée", async () => {
    const { user, saved, requests } = await openAutomation(
      draft([{ id: "check", request: health.id }]),
    );
    await user.click(choose("check"));
    const url = await screen.findByRole("textbox", { name: "URL" });
    await user.clear(url);
    await user.type(url, "/other");
    await waitFor(() => expect(saved().steps[0]?.override).toMatchObject({ url: "/other" }));
    expect(Object.keys(saved().steps[0]!.override!)).toEqual(["url"]);
    // La requête de la collection n'est pas touchée.
    expect(requests.calls.filter(([name]) => name === "save")).toEqual([]);

    await user.click(screen.getByRole("button", { name: "Discard changes" }));
    expect(url).toHaveProperty("value", "https://example.test/health");
    await waitFor(() => expect(saved().steps[0]).toEqual({ id: "check", request: health.id }));
  });

  it("détache la requête puis l'ajoute à la collection", async () => {
    const { user, saved, requests } = await openAutomation(
      draft([{ id: "check", request: health.id, override: { method: "PUT" } }]),
      {
        requestAuth: async () => ({ kind: "none", config: { type: "none" }, source: null }),
        itemCreate: async () => "collection/copy.req.yaml",
        requestRead: async (_c, path) => file(path === health.path ? "Health" : "Copy"),
      },
    );
    await user.click(choose("check"));
    await user.click(await screen.findByRole("button", { name: "Detach" }));
    await waitFor(() =>
      expect(saved().steps[0]).toEqual({
        id: "check",
        http: { name: "Health", method: "PUT", url: "https://example.test/health" },
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Add to collection" }));
    await waitFor(() => expect(saved().steps[0]).toEqual({ id: "check", request: "id-copy" }));
    const [, , , body] = requests.calls.find(([name]) => name === "save")!;
    expect(body).toMatchObject({ id: "id-copy", name: "Copy", method: "PUT" });
  });

  it("réordonne au clavier et renomme une étape avec ses références", async () => {
    const { user, saved } = await openAutomation(
      draft([
        { id: "login", request: health.id },
        { id: "list", request: health.id, with: { t: "{{steps.login.token}}" } },
      ]),
    );
    choose("list").focus();
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    await waitFor(() => expect(saved().steps.map((s) => s.id)).toEqual(["list", "login"]));
    await user.click(choose("login"));
    const id = await screen.findByRole("textbox", { name: /Step ID/ });
    await user.clear(id);
    await user.type(id, "auth{Enter}");
    await waitFor(() => expect(saved().steps[0]?.with).toEqual({ t: "{{steps.auth.token}}" }));
    expect(saved().steps[1]?.id).toBe("auth");
  });

  it("montre l'exécution en direct, la pilote et la compare à la précédente", async () => {
    let emit: (event: AutoEvent) => void = () => {};
    let finish: (report: AutomationReport) => void = () => {};
    const past = [report([result("check", { durationMs: 10, status: 500 })], "OLD")];
    const control = vi.fn(async () => {});
    const start = vi.fn<Transport["automationRun"]>((_c, _d, _start, onEvent) => {
      emit = onEvent;
      return new Promise((resolve) => (finish = resolve));
    });
    const { user, container } = await openAutomation(
      draft([{ id: "check", request: health.id }], { inputs: [{ name: "size", default: "5" }] }),
      {
        automationRun: start,
        automationControl: control,
        automationRuns: async () => [...past],
        automationResponse: async () => ({
          status: 200,
          headers: [["X-Id", "7"]],
          body: '{"token":"abc"}',
          truncated: false,
        }),
      },
    );
    await user.type(screen.getByRole("textbox", { name: "size" }), "9");
    await user.click(screen.getByRole("button", { name: "Run" }));
    expect(start.mock.calls[0]?.[2]).toEqual({
      inputs: { size: "9" },
      fromStep: null,
      stepByStep: false,
      resume: false,
    });

    emit({ event: "waiting", step: "check", until: Date.now() + 60_000, reason: "delay" });
    expect(await screen.findAllByText(/Starts in (60\.0|59\.\d) s/)).toHaveLength(2);
    await user.click(screen.getByRole("button", { name: "Pause" }));
    emit({ event: "paused", step: "check" });
    await user.click(await screen.findByRole("button", { name: "Next step" }));
    expect(control.mock.calls).toEqual([
      ["C1", auto.id, "pause"],
      ["C1", auto.id, "step"],
    ]);

    const done = report([
      result("check", { extracts: [{ name: "token", value: "••••", secret: true }] }),
    ]);
    emit({ event: "stepDone", result: done.steps[0]! });
    past.unshift(done);
    finish(done);
    expect(await screen.findByText("Completed in 1.5 s")).toBeDefined();
    const table = screen.getByRole("table", { name: "Timeline" });
    expect(within(table).getByText("+2 ms")).toBeDefined();
    expect(within(table).getByText("Passed 500")).toBeDefined();
    expect(within(table).getByText(/••••/)).toBeDefined();
    expect(await axeViolations(container)).toEqual([]);
  });

  it("crée un extracteur en choisissant une valeur de la réponse", async () => {
    const { user, saved } = await openAutomation(draft([{ id: "check", request: health.id }]), {
      automationResponse: async () => ({
        status: 200,
        headers: [["X-Id", "7"]],
        body: '{"user":{"token":"abc"}}',
        truncated: false,
      }),
    });
    await user.click(choose("check"));
    await user.click(screen.getByRole("tab", { name: "Response" }));
    await user.click(await screen.findByRole("button", { name: /\$\.user\.token/ }));
    await user.click(screen.getByRole("button", { name: /X-Id/ }));
    await waitFor(() =>
      expect(saved().steps[0]?.extract).toEqual({
        token: { from: "body", path: "$.user.token" },
        "X-Id": { from: "header", name: "X-Id" },
      }),
    );
    const table = await screen.findByRole("table", { name: "Values to extract" });
    expect(within(table).getByDisplayValue("$.user.token")).toBeDefined();
  });

  it("crée un groupe, y dépose une requête et règle sa boucle", async () => {
    const { user, saved } = await openAutomation(draft([{ id: "check", request: health.id }]));
    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.click(await screen.findByRole("menuitem", { name: "Add a group" }));
    fireEvent.drop(await screen.findByText(/Empty group/), {
      dataTransfer: {
        types: [REQUEST_MIME],
        getData: (type: string) => (type === REQUEST_MIME ? getUser.id : ""),
      },
    });
    const steps = () => saved().steps;
    await waitFor(() =>
      expect(steps()[1]).toEqual({
        id: "Group",
        group: { steps: [{ id: "Get-user", request: getUser.id }] },
      }),
    );

    await user.click(choose("Group"));
    await user.selectOptions(await screen.findByRole("combobox", { name: "Repeat" }), "until");
    // Une boucle conditionnelle reçoit toujours un maximum.
    await waitFor(() => expect(steps()[1]?.loop).toEqual({ until: "", maxIterations: 100 }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Repeat" }), "forEach");
    await user.selectOptions(screen.getByRole("combobox", { name: "List" }), "list");
    await user.type(screen.getByRole("textbox", { name: /Values, separated/ }), "fr, en");
    const name = screen.getByRole("textbox", { name: "Item name" });
    await user.clear(name);
    await user.type(name, "lang");
    await user.type(screen.getByRole("textbox", { name: /Delay between/ }), "20-40");
    await waitFor(() =>
      expect(steps()[1]?.loop).toEqual({
        forEach: ["fr", "en"],
        as: "lang",
        maxIterations: 100,
        delayMs: { min: 20, max: 40 },
      }),
    );
    expect(screen.getByText(/\{\{loop\.lang\}\}/)).toBeDefined();

    // Le clavier fait entrer et sortir du groupe.
    const inGroup = () => screen.getByRole("list", { name: "Group" });
    within(inGroup())
      .getByRole("button", { name: /^\d+.*Get-user/ })
      .focus();
    await user.keyboard("{Alt>}{ArrowLeft}{/Alt}");
    await waitFor(() => expect(steps().map((s) => s.id)).toEqual(["check", "Group", "Get-user"]));
    choose("Get-user").focus();
    await user.keyboard("{Alt>}{ArrowRight}{/Alt}");
    await waitFor(() => expect(steps()[1]?.group?.steps?.map((s) => s.id)).toEqual(["Get-user"]));
  });

  it("suit l'itération en cours et remplace celle qui est rejouée", async () => {
    let emit: (event: AutoEvent) => void = () => {};
    let finish: (report: AutomationReport) => void = () => {};
    const past: AutomationReport[] = [];
    const { user, container } = await openAutomation(
      draft([{ id: "check", request: health.id, loop: { times: 3, onError: "retry" } }]),
      {
        automationRun: (_c, _d, _start, onEvent) => {
          emit = onEvent;
          return new Promise((resolve) => (finish = resolve));
        },
        automationRuns: async () => [...past],
      },
    );
    await user.click(screen.getByRole("button", { name: "Run" }));
    const pass = (index: number, extra: Partial<StepResult> = {}) =>
      result("check", { iteration: [index], ...extra });
    act(() => {
      emit({ event: "iteration", step: "check", index: 0, page: false, count: 3, attempt: 1 });
      emit({ event: "stepDone", result: pass(0) });
      emit({ event: "iteration", step: "check", index: 1, page: false, count: 3, attempt: 1 });
      emit({ event: "stepDone", result: pass(1, { state: "failed", status: 500 }) });
    });
    expect(within(list()).getByText(/Iteration 2 of 3/)).toBeDefined();
    const table = () => screen.getByRole("table", { name: "Timeline" });
    expect(within(table()).getByText("500")).toBeDefined();
    act(() =>
      emit({ event: "iteration", step: "check", index: 1, page: false, count: 3, attempt: 2 }),
    );
    expect(within(table()).queryByText("500")).toBeNull();

    const summary = result("check", {
      status: null,
      summary: { iterations: 3, failed: 0, collected: 12 },
    });
    const done = report([pass(0), pass(1), pass(2), summary]);
    past.unshift(done);
    finish(done);
    expect(await within(table()).findByText("3 iterations · 12 items")).toBeDefined();
    expect(within(table()).getByText("[3]", { exact: false })).toBeDefined();
    expect(within(list()).getByText(/Passed · 3 iterations/)).toBeDefined();
    expect(await axeViolations(container)).toEqual([]);
  });

  it("règle une pagination et ses fichiers, et propose de les ignorer dans git", async () => {
    const ignored: string[] = [];
    const { user, saved, container } = await openAutomation(
      draft([{ id: "list", request: health.id }]),
      {
        outputTracked: async (_c, name) => name.startsWith("out/") && ignored.length === 0,
        outputIgnore: async (_c, name) => {
          ignored.push(name);
          return null;
        },
      },
    );
    await user.click(choose("list"));
    await user.click(await screen.findByRole("tab", { name: "Pages and files" }));
    await user.type(screen.getByRole("textbox", { name: /Items to collect/ }), "$.items[[*]");
    await user.selectOptions(screen.getByRole("combobox", { name: "Pagination" }), "cursor");
    await user.type(screen.getByRole("textbox", { name: "Next cursor (JSONPath)" }), "$.next");
    await user.click(screen.getByRole("button", { name: "Add a file" }));
    await user.type(screen.getByRole("textbox", { name: /^File/ }), "out/list.csv");
    await user.type(screen.getByRole("textbox", { name: /Columns/ }), "id, name");
    await waitFor(() =>
      expect(saved().steps[0]).toEqual({
        id: "list",
        request: health.id,
        collect: "$.items[*]",
        paginate: { type: "cursor", param: "cursor", nextFrom: "$.next" },
        outputs: [{ from: "steps.list.collected", file: "out/list.csv", columns: ["id", "name"] }],
      }),
    );
    await user.click(await screen.findByRole("button", { name: "Ignore it" }));
    await waitFor(() => expect(ignored).toEqual(["out/list.csv"]));
    expect(screen.queryByRole("button", { name: "Ignore it" })).toBeNull();
    // Changer de type garde l'arrêt choisi, pas les champs de l'ancien.
    await user.selectOptions(screen.getByRole("combobox", { name: "Pagination" }), "page");
    await waitFor(() =>
      expect(saved().steps[0]?.paginate).toEqual({ type: "page", param: "page", maxPages: 100 }),
    );
    expect(await axeViolations(container)).toEqual([]);
  });

  it("reprend une pagination interrompue et montre les fichiers écrits", async () => {
    const start = vi.fn<Transport["automationRun"]>(async () => done);
    const summary = { iterations: 3, failed: 0, collected: 12, pages: true };
    const done: AutomationReport = {
      ...report([result("list", { iteration: [2] }), result("list", { status: null, summary })]),
      outputs: [
        { file: "exports/a.csv", items: 12, bytes: 2048, error: null },
        {
          file: "../b.csv",
          items: 0,
          bytes: 0,
          error: { code: "automation-output-outside", args: { file: "../b.csv" } },
        },
      ],
    };
    const { user, container } = await openAutomation(draft([{ id: "list", request: health.id }]), {
      automationRun: start,
      automationRuns: async () => (start.mock.calls.length ? [done] : []),
      automationResumable: async () =>
        start.mock.calls.length ? null : { step: "list", pages: 2 },
    });
    await user.click(await screen.findByRole("button", { name: "Resume at page 3" }));
    expect(start.mock.calls[0]?.[2].resume).toBe(true);
    const files = await screen.findByRole("list", { name: "Files" });
    expect(within(files).getByText("12 items · 2 KB")).toBeDefined();
    expect(within(files).getAllByRole("listitem")[0]?.textContent).toContain("../b.csv");
    expect(screen.getByText("3 pages · 12 items")).toBeDefined();
    expect(screen.queryByRole("button", { name: /Resume at/ })).toBeNull();
    expect(await axeViolations(container)).toEqual([]);
  });

  it("ajoute une connexion temps réel et garde ses actions dans le fichier", async () => {
    const { user, saved } = await openAutomation(draft([]));
    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.click(await screen.findByRole("menuitem", { name: "Real-time connection" }));
    await user.type(await screen.findByRole("textbox", { name: "Connection" }), "chat");
    await waitFor(() =>
      expect(saved().steps).toEqual([
        { id: "Connection", ws: { url: "" }, connection: "chat", actions: [] },
      ]),
    );
    expect(screen.getByRole("textbox", { name: "Actions" }).textContent).toContain('"ws"');
  });

  it("édite une étape GraphQL et sa pagination relay", async () => {
    const graphql = { url: "https://shop.test", graphql: { query: "{ products }" } };
    const { user, saved } = await openAutomation(draft([{ id: "list", graphql }]));
    await user.click(choose("list"));
    await user.click(await screen.findByRole("tab", { name: "Query" }));
    await screen.findByRole("textbox", { name: "GraphQL query" }, { timeout: 10_000 });
    await user.click(screen.getByRole("tab", { name: "Pages and files" }));
    await user.selectOptions(screen.getByRole("combobox", { name: "Pagination" }), "relay");
    await user.type(
      screen.getByRole("textbox", { name: "Connection (JSONPath)" }),
      "$.data.products",
    );
    await waitFor(() =>
      expect(saved().steps).toEqual([
        { id: "list", graphql, paginate: { type: "relay", connection: "$.data.products" } },
      ]),
    );
  });

  it("bascule entre liste et graphe sans perdre le brouillon", async () => {
    const flow = draft([
      { id: "start", request: health.id },
      {
        id: "choix",
        branch: [
          { when: "{{ steps.start.status == 200 }}", steps: [{ id: "oui", request: health.id }] },
          { else: true, steps: [{ id: "non", request: health.id }] },
        ],
      },
      {
        id: "deux",
        parallel: [
          { steps: [{ id: "a", request: health.id }] },
          { steps: [{ id: "b", request: getUser.id }] },
        ],
        join: "any",
      },
    ]);
    const { user, saved, container } = await openAutomation(flow, {
      automationRuns: async () => [report([result("start")])],
    });
    await user.click(screen.getByRole("button", { name: "Graph view" }));
    const graph = await screen.findByRole("group", { name: "Flow graph" });
    // Un nœud par étape et un par choix de branche.
    expect(within(graph).getAllByRole("button")).toHaveLength(11);
    expect(within(graph).getByRole("button", { name: "Step start" })).toBeDefined();
    expect(within(graph).getByRole("button", { name: "Step oui" })).toBeDefined();
    // L'état d'une exécution précédente se voit sur les nœuds.
    expect(within(graph).getByRole("button", { name: "Step start" }).textContent).toContain(
      "Passed",
    );

    // Un clic sur un nœud choisit la même étape qu'en liste.
    await user.click(within(graph).getByRole("button", { name: "Step oui" }));
    expect(await screen.findByRole("textbox", { name: /Step ID/ })).toHaveProperty("value", "oui");
    // Bascule aller-retour : le brouillon n'a pas bougé.
    const before = saved();
    await user.click(screen.getByRole("button", { name: "List view" }));
    await user.click(screen.getByRole("button", { name: "Graph view" }));
    expect(saved()).toEqual(before);
    expect(
      within(await screen.findByRole("group", { name: "Flow graph" })).getAllByRole("button"),
    ).toHaveLength(11);
    expect(await axeViolations(container)).toEqual([]);
  });

  it("ajoute des branches et des parallèles et leurs étapes", async () => {
    const { user, saved } = await openAutomation(draft([]));
    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.click(await screen.findByRole("menuitem", { name: "Add a conditional step" }));
    await waitFor(() =>
      expect(saved().steps[0]).toEqual({
        id: "Conditional-branches",
        branch: [
          { when: "", steps: [] },
          { else: true, steps: [] },
        ],
      }),
    );
    fireEvent.change(await screen.findByRole("textbox", { name: "Condition" }), {
      target: { value: "{{ true }}" },
    });
    await waitFor(() => expect(saved().steps[0]?.branch?.[0]?.when).toBe("{{ true }}"));
    await user.click(screen.getAllByRole("button", { name: "Add a step to this branch" })[0]!);
    await waitFor(() =>
      expect(saved().steps[0]?.branch?.[0]?.steps?.map((s) => s.id)).toEqual(["Step"]),
    );
    expect(await screen.findByRole("textbox", { name: /Step ID/ })).toHaveProperty("value", "Step");
    // Sans étape choisie, la nouvelle étape va à la fin de l’automatisation.
    await user.click(screen.getByRole("button", { name: "Inputs and defaults" }));

    await user.click(screen.getByRole("button", { name: "Add a step" }));
    await user.click(await screen.findByRole("menuitem", { name: "Add a parallel step" }));
    await waitFor(() =>
      expect(saved().steps[1]).toEqual({
        id: "Parallel-branches",
        parallel: [{ steps: [] }, { steps: [] }],
      }),
    );
    await user.selectOptions(await screen.findByRole("combobox", { name: "At the join" }), "any");
    await waitFor(() => expect(saved().steps[1]?.join).toBe("any"));
  });
});
