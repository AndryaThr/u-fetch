import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import {
  axeViolations,
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeTransport,
  fakeTrees,
} from "../testing";
import type { RequestDraft, SoapDraft } from "./model";
import { initialResponse, reduceResponse, bodyUrl, formatSize } from "./response";

afterEach(cleanup);

// jsdom ne fournit pas la géométrie des plages dont CodeMirror a besoin.
if (typeof Range !== "undefined") {
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect();
}

const PATH = "collection/users/get-user.req.yaml";

function draft(extra: Partial<RequestDraft> = {}): RequestDraft {
  return {
    format: 1,
    id: "R1",
    name: "Get user",
    method: "GET",
    url: "https://example.test/users/:id?expand=1",
    pathParams: [{ name: "id", value: "42", enabled: true }],
    params: [{ name: "expand", value: "1", enabled: true }],
    headers: [{ name: "X-Test", value: "oui", enabled: true }],
    ...extra,
  };
}

async function openEditor(
  item = entry("request", "Get user", null, { id: "R1", path: PATH }),
  file: unknown = draft(),
) {
  const trees = fakeTrees({ C1: [item] });
  const requests = fakeRequests({ [item.path]: file });
  const collections = fakeCollections([collectionInfo("C1", "Shop")]);
  const transport = fakeTransport({
    ...collections.transport,
    ...trees.transport,
    ...requests.transport,
  });
  const view = render(() => <App transport={transport} />);
  fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  fireEvent.focus(tree);
  fireEvent.keyDown(tree, { key: "Enter" });
  await screen.findByLabelText("URL");
  return { ...view, trees, requests };
}

describe("éditeur de requête", () => {
  it("s'ouvre depuis l'arbre et synchronise URL, paramètres et chemin", async () => {
    await openEditor();
    const url = screen.getByLabelText("URL") as HTMLInputElement;
    expect(url.value).toBe("https://example.test/users/:id?expand=1");
    expect((screen.getByLabelText("Method") as HTMLInputElement).value).toBe("GET");

    fireEvent.input(url, {
      target: { value: "https://example.test/users/:id/posts?x=1&y=a%20b" },
    });
    const names = () => screen.getAllByLabelText("Name") as HTMLInputElement[];
    await waitFor(() => expect(names().map((i) => i.value)).toEqual(["x", "y"]));
    expect((screen.getAllByLabelText("Value")[1] as HTMLInputElement).value).toBe("a b");

    const firstValue = screen.getAllByLabelText("Value")[0] as HTMLInputElement;
    fireEvent.input(firstValue, { target: { value: "9&z" } });
    expect(url.value).toBe("https://example.test/users/:id/posts?x=9%26z&y=a%20b");

    const value = screen.getAllByLabelText("Value")[1] as HTMLInputElement;
    fireEvent.input(value, { target: { value: "" } });
    expect(url.value).toBe("https://example.test/users/:id/posts?x=9%26z&y=");

    fireEvent.click(screen.getByRole("tab", { name: "Path" }));
    const pathNames = screen.getAllByLabelText("Name") as HTMLInputElement[];
    expect(pathNames.map((i) => i.value)).toEqual(["id"]);
    expect((screen.getAllByLabelText("Value")[0] as HTMLInputElement).value).toBe("42");
  });

  it("ajoute un header, l'enregistre automatiquement et affiche les headers implicites", async () => {
    const { requests } = await openEditor();
    fireEvent.click(screen.getByRole("tab", { name: "Headers" }));
    expect(await screen.findByText("Added automatically")).toBeTruthy();
    expect(screen.getByText("Host")).toBeTruthy();
    expect(screen.getByText("Computed on send")).toBeTruthy();

    fireEvent.click(screen.getByRole("button", { name: /Add row/ }));
    const names = screen.getAllByLabelText("Name") as HTMLInputElement[];
    fireEvent.input(names[1]!, { target: { value: "Accept" } });
    fireEvent.input(screen.getAllByLabelText("Value")[1]!, {
      target: { value: "application/json" },
    });
    await waitFor(
      () => {
        const saved = requests.files.get(PATH) as RequestDraft;
        expect(saved.headers?.at(-1)).toMatchObject({
          name: "Accept",
          value: "application/json",
          enabled: true,
        });
      },
      { timeout: 2000 },
    );
    expect(await axeViolations(document.querySelector(".uf-request")!)).toEqual([]);
  });

  it("envoie le brouillon et affiche la réponse", async () => {
    const { requests } = await openEditor();
    fireEvent.click(screen.getByRole("button", { name: /Send/ }));
    await waitFor(() => expect(requests.calls.some((c) => c[0] === "send")).toBe(true));
    const response = await screen.findByRole("region", { name: "Response" });
    expect(within(response).getByText("OK")).toBeTruthy();
    expect(within(response).getByText("200")).toBeTruthy();
    expect(within(response).getByText("Empty body.")).toBeTruthy();
  });

  it("Ctrl+Entrée envoie la requête", async () => {
    const { requests } = await openEditor();
    fireEvent.keyDown(screen.getByLabelText("URL"), { key: "Enter", ctrlKey: true });
    await waitFor(() => expect(requests.calls.some((c) => c[0] === "send")).toBe(true));
  });

  it("édite une requête SOAP (version, action, enveloppe)", async () => {
    const soap: SoapDraft = {
      format: 1,
      id: "S1",
      name: "Add",
      url: "https://example.test/soap",
      soapVersion: "1.1",
      action: "urn:Add",
      headers: [],
      envelope: "<soap:Envelope />",
    };
    const item = entry("soap", "Add", null, {
      id: "S1",
      path: "collection/add.soap.yaml",
      method: "POST",
    });
    const { requests } = await openEditor(item, soap);
    expect(screen.getByRole("tab", { name: "Body" }).getAttribute("aria-selected")).toBe("true");
    const version = screen.getByLabelText("SOAP version") as HTMLSelectElement;
    expect(version.value).toBe("1.1");
    fireEvent.change(version, { target: { value: "1.2" } });
    const action = screen.getByLabelText("SOAP action") as HTMLInputElement;
    fireEvent.input(action, { target: { value: "urn:Add12" } });
    await waitFor(
      () => expect((requests.files.get(item.path) as SoapDraft).soapVersion).toBe("1.2"),
      { timeout: 2000 },
    );
    expect((requests.files.get(item.path) as SoapDraft).action).toBe("urn:Add12");
  });
});

describe("réduction des événements de réponse", () => {
  it("suit les étapes puis le résultat terminal", () => {
    let state = initialResponse();
    state = reduceResponse(state, { event: "dns", ms: 2 });
    state = reduceResponse(state, { event: "connected", ms: 3 });
    state = reduceResponse(state, { event: "progress", down: 10, up: 0 });
    expect(state.phase).toBe("idle");
    expect(state.stages).toEqual({ dns: 2, connected: 3 });
    expect(state.progress).toEqual({ down: 10, up: 0 });
    state = reduceResponse(state, { event: "cancelled" });
    expect(state.phase).toBe("cancelled");
    expect(state.progress).toBeUndefined();
    state = reduceResponse(state, { event: "failed", error: { code: "http-timeout", args: {} } });
    expect(state.phase).toBe("failed");
    expect(state.error?.code).toBe("http-timeout");
  });

  it("construit l'URL du body par identifiant et formate les tailles", () => {
    expect(bodyUrl(7)).toMatch(/\/body\/7$/);
    expect(bodyUrl(7, 10, 20)).toMatch(/\/body\/7\?offset=10&len=20$/);
    expect(formatSize(0)).toBe("0 o");
    expect(formatSize(1536)).toBe("1,50 ko");
  });
});
