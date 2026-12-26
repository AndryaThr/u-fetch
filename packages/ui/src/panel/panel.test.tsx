import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { App } from "../App";
import type { HistoryRow, NoteEdit, NoteView, TreeSnapshot } from "../bindings";
import { fakeTransport } from "../testing";
import { health, openRequest, setup, stubLayout, users } from "../testApp";
import type { Transport } from "../transport";
import { openNotes, threads, unseen } from "./notes";

stubLayout();

const note = (id: string, extra: Partial<NoteView> = {}): NoteView => ({
  id,
  item: health.id,
  field: null,
  replyTo: null,
  resolved: false,
  text: `Texte ${id}`,
  author: "Ana",
  date: 1_700_000_000,
  state: "shared",
  ...extra,
});

/** Collection dont les notes vivent en mémoire. */
function withNotes(initial: NoteView[], overrides: Partial<Transport> = {}) {
  const notes = [...initial];
  let emit = () => {};
  const noteSave = vi.fn(async (_: string, edit: NoteEdit) => {
    const at = notes.findIndex((one) => one.id === edit.id);
    if (at >= 0) notes[at] = { ...notes[at]!, ...edit } as NoteView;
    else
      notes.push(
        note(`N${notes.length + 1}`, {
          ...edit,
          id: `N${notes.length + 1}`,
          author: null,
          date: null,
          state: "pending",
        } as Partial<NoteView>),
      );
    emit();
    return edit.id ?? `N${notes.length}`;
  });
  const context = setup({
    notesList: async () => structuredClone(notes),
    noteSave,
    collectionOpen: async (_id: string, onTree: (snapshot: TreeSnapshot) => void) => {
      emit = () => onTree({ entries: [users, health], issues: [], notes: structuredClone(notes) });
      emit();
      return null;
    },
    ...overrides,
  });
  return { ...context, notes, noteSave };
}

async function openPanel(context: ReturnType<typeof setup>, section?: RegExp) {
  await context.user.click(screen.getByRole("button", { name: "Show or hide the side panel" }));
  const panel = await screen.findByRole("complementary", { name: "Side panel" });
  if (section) await context.user.click(within(panel).getByRole("tab", { name: section }));
  return within(panel);
}

describe("règles des notes", () => {
  it("compte les notes ouvertes sans les réponses", () => {
    const heads = [
      { id: "1", item: "a", resolved: false },
      { id: "2", item: "a", replyTo: "1", resolved: false },
      { id: "3", item: "b", resolved: true },
      { id: "4", item: null, resolved: false },
    ];
    expect(openNotes(heads)).toBe(2);
    expect(openNotes(heads, "a")).toBe(1);
  });

  it("une réponse orpheline reste lisible, et rien n'est nouveau au premier passage", () => {
    const list = [note("1"), note("2", { replyTo: "1" }), note("3", { replyTo: "perdue" })];
    expect(threads(list).map(({ note: { id }, replies }) => [id, replies.length])).toEqual([
      ["3", 0],
      ["1", 1],
    ]);
    expect(unseen(list)).toEqual([]);
    expect(unseen(list, ["1"])).toEqual(["2", "3"]);
  });
});

describe("panneau latéral", () => {
  it("ne calcule rien tant qu'il est fermé, puis une section à la fois", async () => {
    const itemContext = vi.fn(async () => ({
      address: "https://example.test/health?key=••••",
      auth: { kind: "bearer", origin: { path: users.path, name: "Users" } },
      headers: [{ name: "X-Team", value: "core", origin: { path: null, name: null } }],
      remarks: [
        {
          itemId: health.id,
          path: health.path,
          span: { start: 0, end: 0 },
          code: "url-invalid",
          args: { field: "url" },
        },
      ],
    }));
    const notesList = vi.fn(async () => []);
    const itemUsages = vi.fn(async () => [
      { id: null, kind: null, name: "Peak", path: "loads/peak.load.yaml" },
    ]);
    const context = setup({ itemContext, notesList, itemUsages });
    const url = await openRequest(context);
    expect(itemContext).not.toHaveBeenCalled();
    const panel = await openPanel(context);
    await panel.findByText("https://example.test/health?key=••••");
    panel.getByText("From Users");
    panel.getByText("From the settings");
    await panel.findByText("Peak");
    expect(notesList).not.toHaveBeenCalled();

    // Une remarque mène au champ.
    await context.user.click(
      panel.getByRole("button", { name: /not valid once the variables are replaced/ }),
    );
    await waitFor(() => expect(document.activeElement).toBe(url));
  });

  it("garde sa section et son ouverture d'une session à l'autre", async () => {
    const context = setup();
    await openRequest(context);
    await openPanel(context, /^Code/);
    const transport = fakeTransport({
      ...context.collections.transport,
      ...context.trees.transport,
      ...context.requests.transport,
      ...context.settings.transport,
    });
    await waitFor(async () =>
      expect(JSON.parse((await transport.uiStateGet("shell")) ?? "{}")).toMatchObject({
        panel: { visible: true, section: "code" },
      }),
    );
    cleanup();
    render(<App transport={transport} />);
    const panel = await screen.findByRole("complementary", { name: "Side panel" });
    await within(panel).findByText(/curl/);
  });

  it("écrit une note sur un champ, y répond, la marque résolue", async () => {
    const context = withNotes([]);
    await openRequest(context);
    const panel = await openPanel(context, /^Notes/);
    await context.user.click(await panel.findByRole("button", { name: "New note" }));
    await context.user.click(await panel.findByRole("button", { name: "Markdown" }));
    const editor = panel.getByRole("textbox", { name: "New note" });
    await context.user.click(editor);
    await context.user.paste("**Attention** au délai");
    await context.user.selectOptions(panel.getByRole("combobox", { name: "About" }), "url");
    await context.user.click(panel.getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(context.noteSave).toHaveBeenCalledWith("C1", {
        item: health.id,
        field: "url",
        text: "**Attention** au délai",
      }),
    );
    await panel.findByText("Attention");
    panel.getByText("Not shared yet");
    panel.getByRole("tab", { name: "Notes (1 open)" });

    await context.user.click(panel.getByRole("button", { name: "Mark as resolved" }));
    await panel.findByText("No open note.");
    await context.user.click(panel.getByRole("button", { name: "Resolved (1)" }));
    await panel.findByText("Attention");
  });

  it("garde un brouillon de note si le panneau se ferme", async () => {
    const context = withNotes([]);
    await openRequest(context);
    let panel = await openPanel(context, /^Notes/);
    const compose = async () => {
      await context.user.click(panel.getByRole("button", { name: "New note" }));
      await context.user.click(await panel.findByRole("button", { name: "Markdown" }));
      return panel.getByRole("textbox", { name: "New note" });
    };
    await context.user.click(await compose());
    await context.user.paste("pas fini");
    await context.user.click(panel.getByRole("button", { name: "Close the side panel" }));
    panel = await openPanel(context);
    expect((await compose()).textContent).toContain("pas fini");
  });

  it("une note dont l'élément a disparu reste dans la vue du projet", async () => {
    const context = withNotes([note("1", { item: "disparu" }), note("2")]);
    await openRequest(context);
    const panel = await openPanel(context, /^Notes/);
    await panel.findByText("Texte 2");
    expect(panel.queryByText("Texte 1")).toBeNull();
    await context.user.click(panel.getByRole("button", { name: "Whole project" }));
    await panel.findByText("Texte 1");
    panel.getByText("The item this note refers to no longer exists.");
  });

  it("montre l'historique de la requête, sa tendance et la réponse épinglée", async () => {
    const row = (id: number, status: number | null): HistoryRow => ({
      id,
      execId: null,
      collectionId: "C1",
      itemId: health.id,
      sentAt: 1_700_000_000_000 + id,
      method: "GET",
      url: "https://example.test/health",
      host: "example.test",
      status,
      durationMs: id * 10,
      size: 10,
      bodyTruncated: false,
    });
    const rows = [row(3, 500), row(2, 200), row(1, 200)];
    const historyQuery = vi.fn<Transport["historyQuery"]>(async () => rows);
    const responseDiff = vi.fn<Transport["responseDiff"]>(async () => ({
      format: "json",
      changes: 0,
    }));
    const context = setup({
      historyQuery,
      responseDiff,
      responseDiffIgnores: async () => [],
      historyGet: async (_, id) => ({
        row: row(id, 200),
        request: {},
        responseBody: `corps ${id}`,
        tests: [],
      }),
    });
    await openRequest(context);
    const panel = await openPanel(context, /^History/);
    await panel.findByText("Failures: 33% (1 of 3)");
    expect(historyQuery.mock.calls[0]![1]).toMatchObject({ item: health.id });
    await context.user.click(panel.getAllByRole("button", { expanded: false })[1]!);
    await panel.findByText("corps 2");
    await context.user.click(panel.getByRole("button", { name: "Pin as reference" }));
    await panel.findByText("The last send is identical.");
    expect(responseDiff.mock.calls[0]!.slice(1, 3)).toEqual([
      { kind: "history", id: 2 },
      { kind: "history", id: 3 },
    ]);
  });

  it("restaure une version après confirmation, et relit le fichier ouvert", async () => {
    const itemRestore = vi.fn(async () => null);
    const context = setup({
      itemRestore,
      gitStatus: async () => [
        { path: `sous/${health.path}`, index: " ", worktree: "M", conflict: false },
      ],
      itemHistory: async () => [
        {
          commit: {
            id: "abcdef0",
            short: "abcdef",
            parents: [],
            author: "Ana",
            date: 1_700_000_000,
            message: "Ajoute health",
            refs: [],
          },
          path: `sous/${health.path}`,
        },
      ],
    });
    const requestRead = vi.spyOn(context.requests.transport, "requestRead");
    await openRequest(context);
    const panel = await openPanel(context, /^Git/);
    await panel.findByText("Changed since the last commit:");
    await context.user.click(panel.getByRole("button", { name: "Restore this version abcdef" }));
    await context.user.click(
      within(await screen.findByRole("dialog")).getByRole("button", {
        name: "Replace the content",
      }),
    );
    await waitFor(() => expect(itemRestore).toHaveBeenCalledWith("C1", health.path, "abcdef0"));
    requestRead.mockRestore();
  });

  it("montre un dossier depuis l'arbre, et passe par-dessus sur une fenêtre étroite", async () => {
    const width = window.innerWidth;
    window.innerWidth = 700;
    fireEvent(window, new Event("resize"));
    const context = setup();
    await openRequest(context);
    const tree = screen.getByRole("tree");
    fireEvent.contextMenu(within(tree).getByRole("treeitem", { name: /Users/ }));
    await context.user.click(
      await screen.findByRole("menuitem", { name: "Show in the side panel" }),
    );
    const panel = await screen.findByRole("complementary", { name: "Side panel" });
    within(panel).getByRole("heading", { name: "Users" });
    expect(panel.parentElement!.className).toContain("absolute");
    expect(within(panel).queryByRole("tab", { name: "Code" })).toBeNull();
    window.innerWidth = width;
    fireEvent(window, new Event("resize"));
  });
});
