import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { HistoryDetail, HistoryQuery, HistoryRow } from "../bindings";
import { collectionInfo, fakeCollections, fakeTransport, fakeTrees } from "../testing";

afterEach(cleanup);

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

describe("historique (plan 18)", () => {
  it("liste, filtre et ouvre le détail d'une entrée", async () => {
    const queries: HistoryQuery[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: [] });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      historyQuery: async (_collectionId: string, query: HistoryQuery) => {
        queries.push(query);
        return [row];
      },
      historyGet: async () => detail,
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    fireEvent.click(await screen.findByRole("button", { name: "View history" }));
    const dialog = await screen.findByRole("dialog", { name: "History" });
    expect(await within(dialog).findByText(row.url)).toBeTruthy();
    expect(within(dialog).getAllByText("GET").length).toBeGreaterThan(0);
    expect(within(dialog).getAllByText("200").length).toBeGreaterThan(0);

    const searchInput = dialog.querySelector<HTMLInputElement>('input[type="search"]')!;
    fireEvent.input(searchInput, { target: { value: "users" } });
    expect(searchInput.value).toBe("users");
    fireEvent.submit(dialog.querySelector("form")!);
    await waitFor(() =>
      expect(queries.at(-1)).toMatchObject({ text: "users", offset: 0, limit: 50 }),
    );

    fireEvent.click(within(dialog).getByRole("button", { name: `View details for ${row.url}` }));
    await waitFor(() => expect(dialog.textContent).toContain('"method": "GET"'));
    expect(await within(dialog).findByText('{"ok":true}')).toBeTruthy();
  });

  it("rejoue une entrée et l'enregistre dans la collection", async () => {
    const replays: string[] = [];
    const saves: string[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: [] });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      historyQuery: async () => [row],
      historyGet: async () => detail,
      historyReplay: async (_collectionId, _id, mode, onEvent) => {
        replays.push(mode);
        onEvent({
          event: "done",
          meta: { status: 201, timings: { total: 15 } } as never,
        });
        return 2;
      },
      historySave: async (_collectionId, _id, _parent, name) => {
        saves.push(name);
        return `collection/${name}.req.yaml`;
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    fireEvent.click(await screen.findByRole("button", { name: "View history" }));
    const dialog = await screen.findByRole("dialog", { name: "History" });
    fireEvent.click(
      await within(dialog).findByRole("button", { name: `View details for ${row.url}` }),
    );
    fireEvent.click(await within(dialog).findByRole("button", { name: "Replay as sent" }));
    await waitFor(() => expect(dialog.textContent).toContain("Replayed: 201"));
    fireEvent.click(
      within(dialog).getByRole("button", { name: "Replay with current environment" }),
    );
    await waitFor(() => expect(replays).toEqual(["exact", "currentEnvironment"]));

    fireEvent.input(within(dialog).getByLabelText("Request name"), {
      target: { value: "copie" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Save to collection" }));
    await waitFor(() => expect(saves).toEqual(["copie"]));
    expect(await within(dialog).findByText("Saved as collection/copie.req.yaml")).toBeTruthy();
  });
});
