import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type {
  CommitRow,
  CookieDraft,
  CookieView,
  HistoryDetail,
  HistoryRow,
  ImportSummary,
  ItemResult,
  RunEvent,
  RunRequest,
} from "./bindings";
import { formatMs, formatSize, hexDump } from "./request/response";
import { expectedOf } from "./request/responseTools";
import { getUser, health, openRequest, setup, stubLayout, users } from "./testApp";
import { axeViolations } from "./testing";
import type { Transport } from "./transport";

stubLayout();

/** Ouvre la collection, puis un outil du rail. */
async function openTool(context: ReturnType<typeof setup>, name: string) {
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name }));
  return screen.findByRole("dialog");
}

describe("outils de la collection", () => {
  const row: HistoryRow = {
    id: 7,
    execId: 1,
    collectionId: "C1",
    itemId: "R1",
    sentAt: 1_700_000_000_000,
    method: "GET",
    url: "https://api.example.test/users",
    host: "api.example.test",
    status: 200,
    durationMs: 12,
    size: 42,
    bodyTruncated: false,
  };
  const detail: HistoryDetail = {
    row,
    request: { method: "GET", url: row.url, headers: [] },
    responseMeta: { status: 200 },
    responseBody: '{"ok":true}',
    tests: [],
  };

  it("historique : filtre, détail, rejeu et enregistrement", async () => {
    const historyQuery = vi.fn<Transport["historyQuery"]>().mockResolvedValue([row]);
    const historySave = vi
      .fn<Transport["historySave"]>()
      .mockResolvedValue("collection/copie.req.yaml");
    const historyReplay = vi
      .fn<Transport["historyReplay"]>()
      .mockImplementation(async (_collectionId, _id, _mode, onEvent) => {
        onEvent({ event: "done", meta: { status: 201, timings: { total: 15 } } as never });
        return 2;
      });
    const context = setup({
      historyQuery,
      historySave,
      historyReplay,
      historyGet: async () => detail,
    });
    const { user } = context;
    const dialog = await openTool(context, "History");
    await within(dialog).findByText(row.url);
    await user.type(within(dialog).getByRole("searchbox"), "users{Enter}");
    await waitFor(() =>
      expect(historyQuery.mock.lastCall?.[1]).toMatchObject({ text: "users", offset: 0 }),
    );
    await user.click(within(dialog).getByRole("button", { name: `View details for ${row.url}` }));
    await user.click(await within(dialog).findByRole("button", { name: "Replay as sent" }));
    expect(await within(dialog).findByText(/Replayed: 201/)).toBeTruthy();
    const name = within(dialog).getByLabelText("Request name");
    await user.clear(name);
    await user.type(name, "copie");
    await user.click(within(dialog).getByRole("button", { name: "Save to collection" }));
    expect(await within(dialog).findByText("Saved as collection/copie.req.yaml")).toBeTruthy();
    expect(historySave.mock.lastCall?.[3]).toBe("copie");
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("cookies : liste et ajoute", async () => {
    const cookie: CookieView = {
      name: "session",
      value: "abc",
      domain: "example.test",
      path: "/",
      secure: true,
      httpOnly: true,
      hostOnly: true,
      sameSite: null,
      expires: null,
    };
    const drafts: CookieDraft[] = [];
    const context = setup({
      cookiesList: async () => [cookie],
      cookieSet: async (_collectionId, draft) => {
        drafts.push(draft);
        return [cookie];
      },
    });
    const { user } = context;
    const dialog = await openTool(context, "Cookies");
    await within(dialog).findByText("session");
    await user.type(within(dialog).getByLabelText("Name"), "theme");
    await user.type(within(dialog).getByLabelText("Value"), "dark");
    await user.type(within(dialog).getByRole("textbox", { name: "Domain" }), "example.test");
    await user.click(within(dialog).getByRole("button", { name: "Add cookie" }));
    await waitFor(() =>
      expect(drafts.at(-1)).toMatchObject({
        name: "theme",
        value: "dark",
        domain: "example.test",
      }),
    );
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("Git : dessine le graphe et montre le diff d'un commit", async () => {
    const commit = (id: string, parents: string[], message: string): CommitRow => ({
      id,
      short: id.slice(0, 7),
      parents,
      author: "Zoé",
      date: 1_700_000_000,
      message,
      refs: parents.length > 1 ? ["HEAD -> main"] : [],
    });
    const gitCommitDiff = vi.fn<Transport["gitCommitDiff"]>().mockResolvedValue([
      {
        path: "collection/a.req.yaml",
        oldPath: null,
        status: "M",
        additions: 1,
        deletions: 1,
        binary: false,
        patch: "@@ -1 +1 @@\n-url: a\n+url: b\n",
      },
    ]);
    const context = setup({
      gitGraph: async () => ({
        commits: [
          commit("m000000aa", ["b000000aa", "f000000aa"], "Merge feature"),
          commit("f000000aa", ["a000000aa"], "feat: f"),
        ],
        lanes: [
          {
            column: 0,
            color: 0,
            width: 2,
            edges: [
              { from: 0, to: 0, color: 0, top: false },
              { from: 0, to: 1, color: 1, top: false },
            ],
          },
          { column: 1, color: 1, width: 2, edges: [{ from: 1, to: 1, color: 1, top: true }] },
        ],
      }),
      gitCommitDiff,
    });
    const dialog = await openTool(context, "Git");
    expect(await within(dialog).findByText(/Merge feature/)).toBeTruthy();
    expect(within(dialog).getByText("HEAD -> main")).toBeTruthy();
    await context.user.click(within(dialog).getByRole("button", { name: "Show commit m000000" }));
    expect(await within(dialog).findByText(/\+url: b/)).toBeTruthy();
    expect(gitCommitDiff).toHaveBeenCalledWith("C1", "m000000aa");
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("Runner : ordre, résultats, échecs et relance", async () => {
    const plans: RunRequest[] = [];
    let emit: (event: RunEvent) => void = () => {};
    const runCancel = vi.fn<Transport["runCancel"]>().mockResolvedValue();
    const context = setup({
      runStart: async (_collectionId, request, onEvent) => {
        plans.push(request);
        emit = onEvent;
        return "RUN1";
      },
      runCancel,
    });
    const { user } = context;
    const result = (name: string, id: string, passed: boolean): ItemResult => ({
      iteration: 0,
      index: 0,
      id,
      name,
      skipped: false,
      tests: [{ name: "statut", passed, skipped: false, error: passed ? null : "boom" }],
      error: null,
    });
    const dialog = await openTool(context, "Run collection");
    await user.click(within(dialog).getByRole("button", { name: "Move up Health" }));
    await user.click(within(dialog).getByRole("button", { name: "Select all" }));
    await user.click(within(dialog).getByRole("button", { name: "Start the run" }));
    await waitFor(() => expect(plans).toHaveLength(1));
    expect(plans[0]).toMatchObject({ items: [health.path, getUser.path], iterations: 1 });
    await user.click(await within(dialog).findByRole("button", { name: "Stop" }));
    expect(runCancel).toHaveBeenCalledWith("RUN1");

    emit({ event: "itemDone", iteration: 0, index: 0, result: result("Bon", "x", true) });
    emit({
      event: "itemDone",
      iteration: 0,
      index: 1,
      result: result("Raté", getUser.path, false),
    });
    emit({
      event: "finished",
      iterations: 1,
      requests: 2,
      passed: 1,
      failed: 1,
      skipped: 0,
      tests: 2,
      failedTests: 1,
      stopped: true,
    });
    await within(dialog).findByText("The run was stopped before the end.");
    const table = within(dialog).getByRole("table");
    expect(within(table).getByText("Bon")).toBeTruthy();
    await user.click(within(dialog).getByLabelText("Failures only"));
    expect(within(table).queryByText("Bon")).toBeNull();
    expect(within(table).getByText("Raté")).toBeTruthy();
    expect(await axeViolations(dialog)).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Re-run failures" }));
    await waitFor(() => expect(plans[1]?.items).toEqual([getUser.path]));
  });
});

describe("collections", () => {
  const shop = async (context: ReturnType<typeof setup>) => {
    const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
    await context.user.click(collection!);
    return screen.getByRole("main");
  };

  it("ne supprime les fichiers qu'après saisie du nom", async () => {
    const context = setup();
    const { user, collections } = context;
    const main = await shop(context);
    await user.click(within(main).getByRole("button", { name: "Remove" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "Remove" }));
    const name = await within(dialog).findByRole("textbox");
    const confirm = within(dialog)
      .getAllByRole("button")
      .find((button) => (button as HTMLButtonElement).disabled)!;
    expect(collections.calls.some(([call]) => call === "remove")).toBe(false);
    await user.type(name, "Shop");
    await user.click(confirm);
    await waitFor(() => expect(collections.calls).toContainEqual(["remove", "C1", true]));
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(screen.queryByRole("tab", { name: /Shop/ })).toBeNull();
  });

  it("clone un dépôt et l'ouvre", async () => {
    const context = setup();
    const { user, collections } = context;
    await user.click(await screen.findByRole("button", { name: /^Clone/ }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getAllByRole("textbox")[0]!, "https://git.test/repo{Enter}");
    await waitFor(() =>
      expect(collections.calls).toContainEqual(["clone", "https://git.test/repo", null]),
    );
    expect(await screen.findByRole("tab", { name: /repo/ })).toBeTruthy();
  });

  it("importe un texte après aperçu, remarques traduites", async () => {
    const summary: ImportSummary = {
      format: "postman",
      name: "Boutique",
      collections: 1,
      requests: 1,
      nodes: [{ depth: 0, kind: "request", name: "Lister", method: "GET" }],
      environments: [],
      files: [],
      secrets: 0,
      approximations: [],
      ignored: [{ code: "futur", args: {}, location: "" }],
    };
    const importApply = vi.fn<Transport["importApply"]>().mockResolvedValue({ collections: [] });
    const context = setup({ importText: async () => summary, importApply });
    const { user } = context;
    const main = await shop(context);
    await user.click(within(main).getByRole("button", { name: "Import…" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getAllByRole("textbox").at(-1)!, { target: { value: "{}" } });
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(await within(dialog).findByText("Lister")).toBeTruthy();
    expect(within(dialog).getByText(/futur/)).toBeTruthy();
    expect(await axeViolations(dialog)).toEqual([]);
    await user.click(within(dialog).getAllByRole("button").at(-1)!);
    // Importé dans la collection ouverte, choix par défaut.
    await waitFor(() => expect(importApply).toHaveBeenCalledWith("C1", null));
  });

  it("exporte au format choisi et dit ce qu'il ne garde pas", async () => {
    const collectionExport = vi.fn<Transport["collectionExport"]>().mockResolvedValue({
      path: "/tmp/shop",
      approximations: [],
      ignored: [{ code: "lost-auth", args: { type: "hawk" }, location: "/Users" }],
    });
    const context = setup({ collectionExport });
    const { user } = context;
    const main = await shop(context);
    await user.click(within(main).getByRole("button", { name: "Export…" }));
    const dialog = await screen.findByRole("dialog");
    await user.selectOptions(within(dialog).getByRole("combobox"), "opencollection");
    await user.click(within(dialog).getByRole("button", { name: "Export" }));
    expect(await within(dialog).findByText(/\/tmp\/shop/)).toBeTruthy();
    expect(within(dialog).getByText(/\/Users — .*hawk/)).toBeTruthy();
    expect(collectionExport).toHaveBeenCalledWith("C1", null, "opencollection");
    expect(await axeViolations(dialog)).toEqual([]);
  });
});

describe("déplacement dans l'arbre", () => {
  it("déplace au clavier et par glisser, jamais un dossier dans lui-même", async () => {
    const context = setup();
    const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
    await context.user.click(collection!);
    const tree = await screen.findByRole("tree");
    const item = (name: RegExp) => within(tree).getByRole("treeitem", { name });
    const names = () =>
      within(tree)
        .getAllByRole("treeitem")
        .map((row) => row.textContent);
    const transfer = { setData: () => {}, effectAllowed: "" };

    fireEvent.dragStart(item(/Users/), { dataTransfer: transfer });
    fireEvent.drop(item(/Users/), { dataTransfer: transfer });
    expect(names()[0]).toMatch(/Users/);

    item(/Health/).focus();
    fireEvent.click(item(/Users/));
    tree.focus();
    await context.user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(names()[0]).toMatch(/Health/));

    fireEvent.dragStart(item(/Health/), { dataTransfer: transfer });
    fireEvent.drop(item(/Users/), { dataTransfer: transfer });
    await waitFor(() => expect(names()[0]).toMatch(/Users/));
    expect(item(/Health/).getAttribute("aria-level")).toBe("2");
    expect(users.path).toBeTruthy();
  });
});

describe("outils de la réponse", () => {
  const send = async (overrides: Partial<Transport> = {}) => {
    const context = setup(overrides);
    await openRequest(context);
    await context.user.click(screen.getByRole("button", { name: "Send" }));
    await screen.findByText("200 OK");
    return context;
  };

  it("ajoute une assertion au script post-réponse", async () => {
    const { user, requests } = await send({ responseJsonpath: async () => [3] });
    await user.click(screen.getByRole("button", { name: "JSONPath" }));
    const path = screen.getByRole("textbox", { name: "JSONPath" });
    await user.clear(path);
    await user.type(path, "$.total");
    await user.click(screen.getByRole("button", { name: /assertion/i }));
    await user.click((await screen.findAllByRole("menuitem"))[0]!);
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        scripts: { postResponse: 'pm.test("$.total equal", () => {});' },
      }),
    );
    expect(requests.calls).toContainEqual(["assertion", "$.total", "equal", 3]);
  });

  it("enregistre un instantané avec les chemins ignorés", async () => {
    const { user, requests } = await send();
    await user.click(screen.getByRole("button", { name: /snapshot/i }));
    const dialog = await screen.findByRole("dialog");
    await user.type(within(dialog).getAllByRole("textbox")[1]!, "$.date, $.id{Enter}");
    await within(dialog).findByRole("status");
    expect(requests.calls).toContainEqual([
      "snapshot",
      "C1",
      health.path,
      "reference",
      1,
      ["$.date", "$.id"],
    ]);
  });

  it("calcule la valeur attendue et les formats selon la langue", () => {
    expect(expectedOf("type", [1])).toBe("array");
    expect(expectedOf("type", null)).toBe("null");
    expect(expectedOf("length", { a: 1, b: 2 })).toBe(2);
    expect(expectedOf("regex", "a.b")).toBe("^a\\.b$");
    expect(formatSize(2632, "fr")).toBe("2,57 ko");
    expect(formatSize(2632, "en")).toBe("2.57 kB");
    expect(formatMs(1.25, "en")).toMatch(/^1\.[23] ms$/);
    expect(hexDump(new Uint8Array([0x41, 0x00, 0xff]))).toMatch(/41 00 ff/);
  });
});
