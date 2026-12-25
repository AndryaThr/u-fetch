import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type {
  CommitRow,
  CookieDraft,
  CookieView,
  FilePatch,
  GitOverview,
  HistoryDetail,
  HistoryRow,
  ImportSummary,
  ItemResult,
  RestorePreview,
  RunEvent,
  RunRequest,
  TodoItem,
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
    origin: null,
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

  it("charge la suite de l'historique, sans ligne en double", async () => {
    const line = (id: number) => ({ ...row, id, url: `https://a.test/${id}` });
    const all = Array.from({ length: 70 }, (_, i) => line(70 - i));
    // Un envoi de plus entre les deux pages décale tout d'une ligne.
    const historyQuery = vi.fn<Transport["historyQuery"]>(async (_, { offset, limit = 0 }) =>
      offset ? all.slice(offset - 1, offset - 1 + limit) : all.slice(0, limit),
    );
    const context = setup({ historyQuery });
    await openTool(context, "History");
    await context.user.click(await screen.findByRole("button", { name: "Load more" }));
    await waitFor(() => expect(screen.getAllByText(/a\.test/)).toHaveLength(70));
    expect(screen.queryByRole("button", { name: "Load more" })).toBeNull();
  });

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
        file: {
          path: "collection/a.req.yaml",
          oldPath: null,
          status: "M",
          additions: 1,
          deletions: 1,
          binary: false,
          patch: "@@ -1 +1 @@\n-url: a\n+url: b\n",
        },
        changes: [
          {
            path: "headers[X-Trace].value",
            field: "headers",
            name: "X-Trace",
            rest: "value",
            kind: "modified",
            before: "1",
            after: "2",
            patch: null,
            additions: 0,
            deletions: 0,
          },
        ],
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
    await context.user.click(within(dialog).getByRole("tab", { name: "History" }));
    expect(await within(dialog).findByText(/Merge feature/)).toBeTruthy();
    expect(within(dialog).getByText("HEAD -> main")).toBeTruthy();
    await context.user.click(within(dialog).getByRole("button", { name: "Show commit m000000" }));
    expect(await within(dialog).findByText("Header “X-Trace” · value")).toBeTruthy();
    expect(within(dialog).getByText("1 → 2")).toBeTruthy();
    expect(within(dialog).getByText(/\+url: b/)).toBeTruthy();
    expect(gitCommitDiff).toHaveBeenCalledWith("C1", "m000000aa");
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("Git : résout un conflit champ par champ, puis continue ou abandonne", async () => {
    let resolved = false;
    const gitResolve = vi.fn<Transport["gitResolve"]>(async () => {
      resolved = true;
      return null;
    });
    const gitContinue = vi.fn<Transport["gitContinue"]>().mockResolvedValue(null);
    const gitAbort = vi.fn<Transport["gitAbort"]>().mockResolvedValue(null);
    const value = (path: string) => ({ path, field: path, name: null, rest: "", base: "a" });
    const context = setup({
      gitOverview: async () => ({
        branch: "main",
        upstream: null,
        ahead: 0,
        behind: 0,
        dirtyCount: 1,
        lastCommit: null,
        operation: "merge",
      }),
      gitConflicts: async () =>
        resolved
          ? []
          : [
              {
                path: "collection/a.req.yaml",
                deletedBy: null,
                text: "",
                fields: [
                  { ...value("url"), mine: "/mine", theirs: "/theirs", draft: "/mine" },
                  { ...value("docs"), mine: "old", theirs: null, draft: "old" },
                ],
              },
            ],
      gitResolve,
      gitContinue,
      gitAbort,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    const url = await within(dialog).findByRole("group", { name: "URL" });
    const docs = within(dialog).getByRole("group", { name: "Documentation" });
    const proceed = within(dialog).getByRole<HTMLButtonElement>("button", { name: "Continue" });
    const resolve = within(dialog).getByRole<HTMLButtonElement>("button", { name: "Resolve" });
    expect(proceed.disabled).toBe(true);
    expect(await axeViolations(dialog)).toEqual([]);
    await user.click(within(url).getByRole("button", { name: "Edit" }));
    await user.type(within(url).getByLabelText("Value to keep"), "/both");
    expect(resolve.disabled).toBe(true);
    await user.click(within(docs).getByRole("button", { name: "Theirs" }));
    await user.click(resolve);
    expect(gitResolve).toHaveBeenCalledWith("C1", "collection/a.req.yaml", {
      kind: "fields",
      choices: { url: { use: "edit", text: "/mine/both" }, docs: { use: "theirs" } },
    });
    expect(await within(dialog).findByText("All conflicts are resolved.")).toBeTruthy();
    await waitFor(() => expect(proceed.disabled).toBe(false));
    await user.click(proceed);
    expect(gitContinue).toHaveBeenCalledWith("C1");
    await waitFor(() => expect(proceed.disabled).toBe(false));
    await user.click(within(dialog).getByRole("button", { name: "Abort" }));
    expect(gitAbort).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Abort the operation" }));
    await waitFor(() => expect(gitAbort).toHaveBeenCalledWith("C1"));
  });

  it("Historique d'un élément : compare deux versions et restaure après confirmation", async () => {
    const version = (id: string, message: string) => ({
      path: "collection/old.req.yaml",
      commit: {
        id,
        short: id.slice(0, 7),
        parents: [],
        author: "Zoé",
        date: 1_700_000_000,
        message,
        refs: [],
      },
    });
    const itemCompare = vi
      .fn<Transport["itemCompare"]>()
      .mockResolvedValue({ before: "a", after: "a", changes: [] });
    const itemRestore = vi.fn<Transport["itemRestore"]>().mockResolvedValue(null);
    const context = setup({
      itemHistory: async () => [version("b000000aa", "last"), version("a000000aa", "first")],
      itemCompare,
      itemRestore,
    });
    const { user } = context;
    const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
    await user.click(collection!);
    await user.click(await screen.findByRole("button", { name: health.name }));
    await user.click(await screen.findByRole("menuitem", { name: "Version history" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText(/^Same content/)).toBeTruthy();
    expect(itemCompare).toHaveBeenLastCalledWith("C1", health.path, "b000000aa", null);
    await user.selectOptions(within(dialog).getByLabelText("Version"), "a000000aa");
    await user.selectOptions(within(dialog).getByLabelText("Compared with"), "b000000aa");
    await waitFor(() =>
      expect(itemCompare).toHaveBeenLastCalledWith("C1", health.path, "a000000aa", "b000000aa"),
    );
    expect(await axeViolations(dialog)).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Restore this version" }));
    expect(itemRestore).not.toHaveBeenCalled();
    await user.click(await screen.findByRole("button", { name: "Replace the content" }));
    await waitFor(() => expect(itemRestore).toHaveBeenCalledWith("C1", health.path, "a000000aa"));
  });

  it("Git : compare et fusionne une branche, installe le driver", async () => {
    const gitCompare = vi.fn<Transport["gitCompare"]>().mockResolvedValue([]);
    const gitMerge = vi.fn<Transport["gitMerge"]>().mockRejectedValue({ code: "x", args: {} });
    const gitDriverInstall = vi.fn<Transport["gitDriverInstall"]>().mockResolvedValue(null);
    const branch = (name: string, current: boolean) => ({
      name,
      current,
      upstream: null,
      ahead: 0,
      behind: 0,
    });
    const context = setup({
      gitBranches: async () => [branch("main", true), branch("feature", false)],
      gitDriverInstalled: async () => false,
      gitCompare,
      gitMerge,
      gitDriverInstall,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Branches" }));
    const press = async (name: string) =>
      user.click(await within(dialog).findByRole("button", { name }));
    await press("Compare with feature");
    expect(await within(dialog).findByText("No file changed.")).toBeTruthy();
    expect(gitCompare).toHaveBeenCalledWith("C1", "HEAD", "feature");
    await press("Merge feature into the current branch");
    expect(gitMerge).toHaveBeenCalledWith("C1", "feature", false);
    expect(await within(dialog).findByRole("alert")).toBeTruthy();
    await user.click(within(dialog).getByRole("tab", { name: "Tools" }));
    await press("Install the merge driver");
    expect(gitDriverInstall).toHaveBeenCalledWith("C1");
  });

  it("Git : montre un secret indexé, bloque le commit et le convertit", async () => {
    const finding = {
      path: "collection/users.req.yaml",
      line: 8,
      column: 20,
      rule: "github-pat",
      fingerprint: "a".repeat(64),
    };
    let findings = [finding];
    const gitCommit = vi
      .fn<Transport["gitCommit"]>()
      .mockRejectedValue({ code: "git-secret-scan", args: { count: 1 } });
    const secretScanAllow = vi.fn<Transport["secretScanAllow"]>().mockResolvedValue([]);
    const secretConvert = vi.fn<Transport["secretConvert"]>().mockImplementation(async () => {
      findings = [];
      return {
        path: finding.path,
        line: finding.line,
        column: finding.column,
        rule: finding.rule,
        fingerprint: finding.fingerprint,
        name: "MY_TOKEN",
        environment: "ENV1",
        environmentPath: "environments/dev.yaml",
      };
    });
    const context = setup({
      gitCommit,
      gitStatus: async () => [
        { path: "collection/users.req.yaml", index: "M", worktree: " ", conflict: false },
      ],
      secretScanAllow,
      secretConvert,
      secretScan: async () => ({ findings, files: 3 }),
      environmentsList: async () => ({
        environments: [
          {
            id: "ENV1",
            name: "dev",
            protected: false,
            active: true,
            path: "environments/dev.yaml",
            draft: {},
            variables: [],
          },
        ],
        active: "ENV1",
        globals: [],
        collection: [],
      }),
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    expect(await within(dialog).findByText("GitHub personal access token")).toBeTruthy();
    expect(within(dialog).getByText(/1 potential secret/)).toBeTruthy();
    await user.type(within(dialog).getByLabelText("Commit message"), "test: secret");
    await user.click(within(dialog).getByRole("button", { name: "Commit" }));
    expect(gitCommit).toHaveBeenCalledWith("C1", "test: secret", false, false);
    expect((await within(dialog).findByRole("alert")).textContent).toMatch(/Commit blocked/);
    await user.type(within(dialog).getByLabelText("Variable name (optional)"), "MY_TOKEN");
    await user.click(within(dialog).getByRole("button", { name: "Convert to secret" }));
    await waitFor(() =>
      expect(secretConvert).toHaveBeenCalledWith("C1", finding, "ENV1", "MY_TOKEN"),
    );
    expect(await within(dialog).findByText("“MY_TOKEN” saved in the keychain.")).toBeTruthy();
    expect(within(dialog).getByText("No secret in staged files.")).toBeTruthy();
    // Le résultat a changé : on remet un secret pour tester l'allowlist.
    findings = [finding];
    await user.click(within(dialog).getByRole("button", { name: "Refresh" }));
    await user.click(await within(dialog).findByRole("button", { name: "Allow" }));
    expect(secretScanAllow).toHaveBeenCalledWith("C1", finding.fingerprint, true);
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
    const rows = () => within(within(dialog).getByRole("list")).getAllByRole("listitem");
    const swap = () => {
      fireEvent.dragStart(rows()[0]!, { dataTransfer: { setData: () => {} } });
      fireEvent.drop(rows()[1]!);
    };
    expect(rows()[0]!.textContent).toContain("Health");
    swap();
    expect(rows()[1]!.textContent).toContain("Health");
    swap();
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

  it("Changements : indexe une ligne par patch partiel, aide Conventional Commits et signe", async () => {
    const patch: FilePatch = {
      path: "collection/a.req.yaml",
      staged: false,
      binary: false,
      hunks: [
        {
          id: 0,
          header: "@@ -1,2 +1,2 @@",
          oldStart: 1,
          oldCount: 2,
          newStart: 1,
          newCount: 2,
          lines: [
            { kind: "context", text: "url: a", oldLine: 1, newLine: 1, id: 0 },
            { kind: "del", text: "url: old", oldLine: 2, newLine: null, id: 1 },
            { kind: "add", text: "url: new", oldLine: null, newLine: 2, id: 2 },
          ],
        },
      ],
    };
    const gitFileDiff = vi.fn<Transport["gitFileDiff"]>().mockResolvedValue(patch);
    const gitStageLines = vi.fn<Transport["gitStageLines"]>().mockResolvedValue({} as GitOverview);
    const gitCommit = vi.fn<Transport["gitCommit"]>().mockResolvedValue({} as GitOverview);
    const context = setup({
      gitStatus: async () => [
        { path: "collection/a.req.yaml", index: " ", worktree: "M", conflict: false },
      ],
      gitFileDiff,
      gitStageLines,
      gitCommit,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(await within(dialog).findByRole("button", { name: /a\.req\.yaml/ }));
    await waitFor(() =>
      expect(gitFileDiff).toHaveBeenCalledWith("C1", "collection/a.req.yaml", false),
    );
    await user.click(await within(dialog).findByRole("checkbox", { name: /Select line 2 \+/ }));
    await user.click(within(dialog).getByRole("button", { name: "Stage selection (1)" }));
    await waitFor(() =>
      expect(gitStageLines).toHaveBeenCalledWith("C1", "collection/a.req.yaml", [2]),
    );
    await waitFor(() => expect(gitFileDiff).toHaveBeenCalledTimes(2));
    await user.click(within(dialog).getByText("Conventional Commits helper"));
    await user.selectOptions(within(dialog).getByLabelText("Commit type"), "fix");
    await user.type(within(dialog).getByLabelText("Scope (optional)"), "git");
    await user.type(within(dialog).getByLabelText("Short description"), "corrige la ligne");
    await user.click(within(dialog).getByRole("button", { name: "Compose the message" }));
    expect((within(dialog).getByLabelText("Commit message") as HTMLTextAreaElement).value).toBe(
      "fix(git): corrige la ligne",
    );
    await user.click(within(dialog).getByRole("checkbox", { name: "Add Signed-off-by" }));
    await user.click(within(dialog).getByRole("button", { name: "Commit" }));
    await waitFor(() =>
      expect(gitCommit).toHaveBeenCalledWith("C1", "fix(git): corrige la ligne", false, true),
    );
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("Historique : ouvre la forge, crée une branche ici et confirme un reset hard", async () => {
    const commit: CommitRow = {
      id: "c111111aaa",
      short: "c111111",
      parents: [],
      author: "Zoé",
      date: 1_700_000_000,
      message: "feat: c",
      refs: [],
    };
    const gitCommitDiff = vi.fn<Transport["gitCommitDiff"]>().mockResolvedValue([]);
    const gitCommitUrl = vi
      .fn<Transport["gitCommitUrl"]>()
      .mockResolvedValue("https://github.com/o/r/commit/c111111aaa");
    const openExternal = vi.fn<Transport["openExternal"]>().mockResolvedValue(null);
    const gitBranchAt = vi.fn<Transport["gitBranchAt"]>().mockResolvedValue({} as GitOverview);
    const preview: RestorePreview = {
      target: commit.id,
      short: commit.short,
      message: commit.message,
      date: commit.date,
      files: [{ path: "a.txt", additions: 1, deletions: 2, binary: false }],
      additions: 1,
      deletions: 2,
      commitsRemoved: 1,
      commitsRestored: 0,
      operation: "",
    };
    const gitResetPreview = vi.fn<Transport["gitResetPreview"]>().mockResolvedValue(preview);
    const gitReset = vi.fn<Transport["gitReset"]>().mockResolvedValue({} as GitOverview);
    const context = setup({
      gitGraph: async () => ({ commits: [commit], lanes: [] }),
      gitCommitDiff,
      gitCommitUrl,
      openExternal,
      gitBranchAt,
      gitResetPreview,
      gitReset,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "History" }));
    await user.click(await within(dialog).findByRole("button", { name: "Show commit c111111" }));
    await user.click(await within(dialog).findByRole("button", { name: "Open on forge" }));
    await waitFor(() =>
      expect(openExternal).toHaveBeenCalledWith("https://github.com/o/r/commit/c111111aaa"),
    );
    await user.click(within(dialog).getByRole("button", { name: "Create a branch here" }));
    await user.type(await screen.findByLabelText("Branch name"), "sujet");
    await user.click(screen.getByRole("button", { name: "Create the branch" }));
    await waitFor(() => expect(gitBranchAt).toHaveBeenCalledWith("C1", "sujet", commit.id));
    await user.click(within(dialog).getByRole("button", { name: "Hard reset" }));
    const confirm = await screen.findByRole("dialog", { name: "Reset hard to c111111?" });
    expect(within(confirm).getByText(/1 file\(s\) changed/)).toBeTruthy();
    expect(within(confirm).getByText("a.txt (+1 −2)")).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Hard reset" }));
    await waitFor(() => expect(gitReset).toHaveBeenCalledWith("C1", commit.id, "hard"));
  });

  it("Branches : confirme la suppression d'une branche non fusionnée avec ses commits perdus", async () => {
    const branch = (name: string, current: boolean) => ({
      name,
      current,
      upstream: null,
      ahead: 0,
      behind: 0,
    });
    const gitBranchUnmerged = vi.fn<Transport["gitBranchUnmerged"]>().mockResolvedValue(2);
    const gitBranchDelete = vi
      .fn<Transport["gitBranchDelete"]>()
      .mockResolvedValue({} as GitOverview);
    const context = setup({
      gitBranches: async () => [branch("main", true), branch("feature", false)],
      gitBranchUnmerged,
      gitBranchDelete,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Branches" }));
    await user.click(await within(dialog).findByRole("button", { name: "Delete" }));
    const confirm = await screen.findByRole("dialog", { name: "Delete branch feature?" });
    expect(
      within(confirm).getByText("2 commit(s) of feature are not in HEAD and will be lost."),
    ).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Delete forcefully" }));
    await waitFor(() => expect(gitBranchDelete).toHaveBeenCalledWith("C1", "feature", true));
  });

  it("Remotes : ajoute un distant et n'offre que force-with-lease avec confirmation", async () => {
    const gitRemoteAdd = vi.fn<Transport["gitRemoteAdd"]>().mockResolvedValue({} as GitOverview);
    const gitPushForceWithLease = vi
      .fn<Transport["gitPushForceWithLease"]>()
      .mockResolvedValue({} as GitOverview);
    const context = setup({ gitRemoteAdd, gitPushForceWithLease });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Remotes" }));
    await user.type(within(dialog).getByLabelText("Remote name"), "upstream");
    await user.type(
      within(dialog).getByLabelText("Remote URL (HTTPS or SSH)"),
      "git@github.com:o/r.git",
    );
    await user.click(within(dialog).getByRole("button", { name: "Add the remote" }));
    await waitFor(() =>
      expect(gitRemoteAdd).toHaveBeenCalledWith("C1", "upstream", "git@github.com:o/r.git"),
    );
    await waitFor(() =>
      expect(
        within(dialog).getByRole<HTMLButtonElement>("button", {
          name: "Push force-with-lease",
        }).disabled,
      ).toBe(false),
    );
    await user.click(within(dialog).getByRole("button", { name: "Push force-with-lease" }));
    const confirm = await screen.findByRole("dialog", {
      name: "Overwrite the remote branch with force-with-lease?",
    });
    expect(within(confirm).getByText(/remote commit\(s\) behind/)).toBeTruthy();
    await user.click(within(confirm).getByRole("button", { name: "Push force-with-lease" }));
    await waitFor(() => expect(gitPushForceWithLease).toHaveBeenCalledWith("C1", null));
  });

  it("Annuler : montre l'aperçu du reflog et restaure après confirmation", async () => {
    const preview: RestorePreview = {
      target: "aaa1111",
      short: "aaa1111",
      message: "feat: x",
      date: 1_700_000_000,
      files: [],
      additions: 0,
      deletions: 0,
      commitsRemoved: 1,
      commitsRestored: 0,
      operation: "commit",
    };
    const gitUndoPreview = vi.fn<Transport["gitUndoPreview"]>().mockResolvedValue(preview);
    const gitUndo = vi.fn<Transport["gitUndo"]>().mockResolvedValue({} as GitOverview);
    const context = setup({
      gitReflog: async () => [
        {
          id: "aaa1111",
          short: "aaa1111",
          selector: "HEAD@{0}",
          message: "commit: feat: x",
          date: 1_700_000_000,
        },
      ],
      gitUndoPreview,
      gitUndo,
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Undo" }));
    expect(await within(dialog).findByText("Detected operation: commit")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Undo the last operation" }));
    const confirm = await screen.findByRole("dialog", { name: "Undo commit?" });
    await user.click(within(confirm).getByRole("button", { name: "Undo the last operation" }));
    await waitFor(() => expect(gitUndo).toHaveBeenCalledWith("C1"));
  });

  it("Stash, étiquettes et .gitignore : options, aperçu et enregistrement", async () => {
    const gitStashPush = vi.fn<Transport["gitStashPush"]>().mockResolvedValue({} as GitOverview);
    const gitStashShow = vi
      .fn<Transport["gitStashShow"]>()
      .mockResolvedValue("diff --git a/a b/a\n+a\n");
    const gitTagCreate = vi.fn<Transport["gitTagCreate"]>().mockResolvedValue({} as GitOverview);
    const gitWriteIgnore = vi
      .fn<Transport["gitWriteIgnore"]>()
      .mockResolvedValue({} as GitOverview);
    const context = setup({
      gitStashList: async () => [
        { index: 0, selector: "stash@{0}", id: "abc", message: "WIP", date: 1_700_000_000 },
      ],
      gitStashPush,
      gitStashShow,
      gitTagCreate,
      gitWriteIgnore,
      gitReadIgnore: async () => ".ufetch/\n",
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Stash" }));
    await user.type(within(dialog).getByLabelText("Stash message"), "wip");
    await user.click(within(dialog).getByRole("checkbox", { name: "Include untracked files" }));
    await user.click(within(dialog).getByRole("button", { name: "Stash changes" }));
    await waitFor(() => expect(gitStashPush).toHaveBeenCalledWith("C1", "wip", true));
    await user.click(await within(dialog).findByRole("button", { name: "Preview" }));
    expect(await within(dialog).findByText("+a")).toBeTruthy();
    expect(gitStashShow).toHaveBeenCalledWith("C1", 0);
    await user.click(within(dialog).getByRole("tab", { name: "Tags" }));
    await user.type(within(dialog).getByLabelText("Tag name"), "v1");
    await user.type(within(dialog).getByLabelText("Message (empty: lightweight tag)"), "release");
    await user.click(within(dialog).getByRole("button", { name: "Create the tag" }));
    await waitFor(() => expect(gitTagCreate).toHaveBeenCalledWith("C1", "v1", "release", null));
    await user.click(within(dialog).getByRole("tab", { name: "Tools" }));
    const ignore = within(dialog).getByLabelText("Content of .gitignore") as HTMLTextAreaElement;
    expect(ignore.value).toBe(".ufetch/\n");
    fireEvent.change(ignore, { target: { value: ".ufetch/\n*.log" } });
    await user.click(within(dialog).getByRole("button", { name: "Save .gitignore" }));
    await waitFor(() => expect(gitWriteIgnore).toHaveBeenCalledWith("C1", ".ufetch/\n*.log"));
  });

  it("Git : le blâme d'un champ navigue dans ses versions", async () => {
    const fieldBlame = vi.fn<Transport["fieldBlame"]>().mockResolvedValue([
      { commit: "b000000aa", author: "Zoé", date: 1_700_000_100, message: "url v2", value: "/v2" },
      {
        commit: "a000000aa",
        author: "Alice",
        date: 1_700_000_000,
        message: "url v1",
        value: "/v1",
      },
    ]);
    const context = setup({ fieldBlame });
    const { user } = context;
    await openRequest(context);
    await user.click(screen.getByRole("button", { name: "Field history" }));
    const dialog = await screen.findByRole("dialog");
    expect(await within(dialog).findByText("Modified by Zoé in b000000")).toBeTruthy();
    expect(within(dialog).getByText("/v2")).toBeTruthy();
    expect(fieldBlame).toHaveBeenCalledWith("C1", "id-health", "url");
    await user.click(within(dialog).getByRole("button", { name: "Previous version" }));
    expect(await within(dialog).findByText("Modified by Alice in a000000")).toBeTruthy();
    expect(within(dialog).getByText("/v1")).toBeTruthy();
  });

  it("Git : rebase interactif, réordonne, montre l'aperçu et lance", async () => {
    const one = "1".repeat(40);
    const two = "2".repeat(40);
    const row = (id: string, message: string, date: number) => ({
      id,
      short: id.slice(0, 7),
      parents: [],
      author: "Zoé",
      date,
      message,
      refs: [],
    });
    const plan: TodoItem[] = [
      { commit: one, action: { action: "pick" } },
      { commit: two, action: { action: "pick" } },
    ];
    const gitRebasePlan = vi.fn<Transport["gitRebasePlan"]>().mockResolvedValue(plan);
    const gitRebasePreview = vi
      .fn<Transport["gitRebasePreview"]>()
      .mockImplementation(async (_id, _base, todo) => ({
        commits: todo
          .filter((item) => item.action.action !== "drop")
          .map((item) => ({
            commit: item.commit,
            message: item.commit === one ? "first" : "second",
            merged: [],
          })),
        dropped: todo.filter((item) => item.action.action === "drop").map((item) => item.commit),
      }));
    const gitRebaseInteractive = vi
      .fn<Transport["gitRebaseInteractive"]>()
      .mockResolvedValue({} as GitOverview);
    const context = setup({
      gitRebasePlan,
      gitRebasePreview,
      gitRebaseInteractive,
      gitLog: async () => [row(one, "first", 1), row(two, "second", 2)],
    });
    const { user } = context;
    const dialog = await openTool(context, "Git");
    await user.click(within(dialog).getByRole("tab", { name: "Interactive rebase" }));
    await user.type(within(dialog).getByLabelText("Rebase base"), "HEAD~2");
    await user.click(within(dialog).getByRole("button", { name: "Load commits" }));
    expect(await within(dialog).findByText("first")).toBeTruthy();
    expect(gitRebasePlan).toHaveBeenCalledWith("C1", "HEAD~2");
    await waitFor(() => expect(gitRebasePreview).toHaveBeenCalledWith("C1", "HEAD~2", plan));
    await user.click(within(dialog).getAllByRole("button", { name: "Move down" })[0]!);
    await waitFor(() =>
      expect(gitRebasePreview).toHaveBeenLastCalledWith("C1", "HEAD~2", [plan[1], plan[0]]),
    );
    await user.click(within(dialog).getAllByRole("button", { name: /Actions for/ })[0]!);
    await user.click(await screen.findByRole("menuitem", { name: "Drop" }));
    await waitFor(() =>
      expect(gitRebasePreview).toHaveBeenLastCalledWith("C1", "HEAD~2", [
        { commit: two, action: { action: "drop" } },
        plan[0],
      ]),
    );
    await user.click(within(dialog).getByRole("button", { name: "Rebase" }));
    await user.click(await screen.findByRole("button", { name: "Start rebase" }));
    await waitFor(() =>
      expect(gitRebaseInteractive).toHaveBeenCalledWith("C1", "HEAD~2", [
        { commit: two, action: { action: "drop" } },
        plan[0],
      ]),
    );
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
    // Une requête ouverte se ferme avec sa collection.
    await user.click(await screen.findByRole("treeitem", { name: /Health/ }));
    await screen.findByRole("tab", { name: /Health/ });
    await user.click(screen.getByRole("tab", { name: /Shop/ }));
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
    expect(screen.queryByRole("tab", { name: /Shop|Health/ })).toBeNull();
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
      automations: ["Suite"],
      files: [],
      missing: ["https://x.test/types.xsd"],
      secrets: 0,
      approximations: [],
      ignored: [{ code: "futur", args: {}, location: "" }],
    };
    const importFetch = async () => ({ ...summary, missing: [] });
    const importApply = vi.fn<Transport["importApply"]>().mockResolvedValue({ collections: [] });
    const context = setup({ importText: async () => summary, importFetch, importApply });
    const { user } = context;
    const main = await shop(context);
    await user.click(within(main).getByRole("button", { name: "Import…" }));
    const dialog = await screen.findByRole("dialog");
    fireEvent.change(within(dialog).getAllByRole("textbox").at(-1)!, { target: { value: "{}" } });
    await user.click(within(dialog).getByRole("button", { name: "Preview" }));
    expect(await within(dialog).findByText("Lister")).toBeTruthy();
    expect(within(dialog).getByText(/futur/)).toBeTruthy();
    expect(within(dialog).getByText("Automations: Suite")).toBeTruthy();
    // L'adresse est montrée ; rien ne part avant le clic.
    expect(within(dialog).getByText("https://x.test/types.xsd")).toBeTruthy();
    await user.click(within(dialog).getByRole("button", { name: "Download these schemas" }));
    await waitFor(() => expect(within(dialog).queryByText("https://x.test/types.xsd")).toBeNull());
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
    const { user, requests } = await send({
      responseJsonpath: async () => ({ values: [3], more: true }),
    });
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
    await user.click(screen.getByRole("button", { name: "Filter" }));
    await screen.findByText(/only the first .*1.* results/i);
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

  it("synchronise après un commit et récupère en arrière-plan, si on le demande", async () => {
    const calls: string[] = [];
    const call = (name: string) => async () => {
      calls.push(name);
      return {} as GitOverview;
    };
    const context = setup({
      gitStatus: async () => [
        { path: "collection/a.req.yaml", index: "M", worktree: " ", conflict: false },
      ],
      gitRemotes: async () => [{ name: "origin", url: "https://git.test/a" }],
      gitCommit: call("commit"),
      gitPull: call("pull"),
      gitPush: call("push"),
      gitFetch: call("fetch"),
    });
    const dialog = await openTool(context, "Git");
    const commit = async () => {
      await context.user.type(await within(dialog).findByLabelText("Commit message"), "feat: a");
      await context.user.click(within(dialog).getByRole("button", { name: "Commit" }));
    };
    await commit();
    await waitFor(() => expect(calls).toEqual(["commit"]));
    calls.length = 0;
    act(() => {
      context.settings.replace({ git: { autoFetch: true, syncAfterCommit: true } });
    });
    await waitFor(() => expect(calls).toEqual(["fetch"]));
    calls.length = 0;
    await commit();
    await waitFor(() => expect(calls.slice(0, 1)).toEqual(["commit"]));
    await waitFor(() => expect(calls.at(-1)).toBe("push"));
  });
});
