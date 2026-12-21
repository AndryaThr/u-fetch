import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it, vi } from "vitest";
import { App } from "../App";
import {
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeTransport,
  fakeTrees,
} from "../testing";
import type { TablePage } from "../bindings";

afterEach(() => {
  cleanup();
  vi.unstubAllGlobals();
});

if (typeof Range !== "undefined") {
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
}

const PATH = "collection/users/get-user.req.yaml";

async function openWithResponse(
  options: {
    body?: string;
    jsonpath?: unknown[];
    table?: TablePage;
  } = {},
) {
  const text = options.body ?? '{"items":[{"id":1,"name":"a"},{"id":2,"name":"b"}]}';
  const bytes = new TextEncoder().encode(text);
  const item = entry("request", "Get user", null, { id: "R1", path: PATH });
  const trees = fakeTrees({ C1: [item] });
  const requests = fakeRequests({
    [PATH]: { format: 1, id: "R1", name: "Get user", method: "GET", url: "https://example.test/" },
  });
  const collections = fakeCollections([collectionInfo("C1", "Shop")]);
  const transport = fakeTransport({
    ...collections.transport,
    ...trees.transport,
    ...requests.transport,
    async requestSend(_collectionId, _path, _request, onEvent) {
      onEvent({
        event: "done",
        meta: {
          status: 200,
          reason: "OK",
          version: "HTTP/1.1",
          headers: [
            { name: "Content-Type", value: "application/json" },
            { name: "Set-Cookie", value: "session=abc; HttpOnly" },
          ],
          size: bytes.length,
          timings: {
            namelookup: 1,
            connect: 2,
            appconnect: 3,
            pretransfer: 4,
            starttransfer: 5,
            total: 6,
          },
          remoteIp: "127.0.0.1",
          url: "https://example.test/",
          redirects: 0,
          onDisk: false,
          compressedSize: null,
          setCookies: [],
        },
      });
      return 1;
    },
    responseJsonpath: async () => (options.jsonpath ?? []) as never,
    responseTable: async () => options.table ?? { columns: [], rows: [], total: 0, offset: 0 },
  });
  vi.stubGlobal(
    "fetch",
    async () =>
      new Response(bytes, { status: 200, headers: { "Content-Type": "application/json" } }),
  );
  render(() => <App transport={transport} />);
  fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  fireEvent.focus(tree);
  fireEvent.keyDown(tree, { key: "Enter" });
  await screen.findByLabelText("URL");
  fireEvent.click(screen.getByRole("button", { name: /Send/ }));
  const response = await screen.findByRole("region", { name: "Response" });
  await within(response).findByText((content) => content.includes('"name": "a"'));
  return { response, requests };
}

describe("visualiseur de réponse (plan 17)", () => {
  it("propose Pretty, Raw, Hex, Preview sandboxée, cookies et temps", async () => {
    const { response } = await openWithResponse();
    expect(within(response).getByRole("tab", { name: "Pretty" })).toBeTruthy();
    fireEvent.click(within(response).getByRole("tab", { name: "Raw" }));
    expect(response.querySelector(".uf-response-body")?.textContent).toContain('"items"');
    fireEvent.click(within(response).getByRole("tab", { name: "Hex" }));
    expect(response.querySelector(".uf-response-body")?.textContent).toContain("7b 22");
    fireEvent.click(within(response).getByRole("tab", { name: "Preview" }));
    const frame = within(response).getByTitle("Preview") as HTMLIFrameElement;
    expect(frame.getAttribute("sandbox")).toBe("");
    expect(frame.getAttribute("srcdoc")).toContain('"items"');
    fireEvent.click(within(response).getByRole("tab", { name: "Cookies" }));
    expect(within(response).getByText("session=abc")).toBeTruthy();
    fireEvent.click(within(response).getByRole("tab", { name: "Timings" }));
    expect(within(response).getByText(/Total/)).toBeTruthy();
  });

  it("lance JSONPath et la vue tableau par le transport", async () => {
    const { response } = await openWithResponse({
      jsonpath: [{ label: "resultat-jsonpath" }],
      table: { columns: ["id", "name"], rows: [[1, "a"]], total: 2, offset: 0 },
    });
    const field = within(response).getByLabelText("JSONPath") as HTMLInputElement;
    fireEvent.input(field, { target: { value: "$.items[*].name" } });
    fireEvent.click(within(response).getByRole("button", { name: "Filter" }));
    await waitFor(() => expect(response.textContent).toContain("resultat-jsonpath"));
    await waitFor(() =>
      expect(
        (within(response).getByRole("button", { name: "Table" }) as HTMLButtonElement).disabled,
      ).toBe(false),
    );
    fireEvent.click(within(response).getByRole("button", { name: "Table" }));
    expect(await within(response).findByRole("columnheader", { name: "name" })).toBeTruthy();
    expect(within(response).getByText("a")).toBeTruthy();
  });

  it("génère une assertion post-response au clic droit sur une valeur JSON", async () => {
    const { response, requests } = await openWithResponse();
    const line = within(response).getByText((content) => content.includes('"name": "a"'));
    fireEvent.contextMenu(line);
    expect(within(response).getByRole("menu", { name: "Generate an assertion" })).toBeTruthy();
    fireEvent.click(within(response).getByRole("menuitem", { name: "Equals" }));
    await waitFor(
      () => {
        const saved = requests.files.get(PATH) as {
          scripts?: { postResponse?: string };
        };
        expect(saved.scripts?.postResponse).toContain("pm.test(");
      },
      { timeout: 2500 },
    );
    expect(requests.calls.some((call) => call[0] === "assertion")).toBe(true);
  });
});
