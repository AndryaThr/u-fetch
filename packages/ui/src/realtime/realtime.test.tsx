import { screen, within } from "@testing-library/react";
import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Event as RealtimeEvent, ExecEvent, LiveUpdate } from "../bindings";
import { openRequest, setup, stubLayout } from "../testApp";
import { entry, fakeRequests, fakeTrees } from "../testing";
import { closeCode, contentOf } from "./Journal";
import { MAX_EVENTS } from "../request/response";
import { assemble, filterEvents, rates, reduceLive, type LiveState } from "./live";
import { writePath } from "./model";

const event = (seq: number, extra: Partial<RealtimeEvent> = {}): RealtimeEvent => ({
  seq,
  direction: "received",
  at: seq * 100,
  kind: "text",
  size: 10,
  text: `{"n":${seq}}`,
  binary: false,
  ...extra,
});
const empty: LiveState = {
  phase: "open",
  attempt: 0,
  events: [],
  totals: { sent: 0, received: 0, bytes: 0 },
  reports: [],
};

describe("journal", () => {
  it("borne les messages gardés sans fausser les totaux", () => {
    const events = Array.from({ length: MAX_EVENTS + 5 }, (_, i) => event(i + 1));
    const state = reduceLive(empty, { event: "events", events });
    expect(state.events).toHaveLength(MAX_EVENTS);
    expect(state.events[0]!.seq).toBe(6);
    expect(state.totals.received).toBe(MAX_EVENTS + 5);
  });

  it("filtre par sens, type, texte et expression régulière", () => {
    const events = [event(1), event(2, { direction: "sent", text: "salut" }), event(3)];
    const all = { direction: "all", kind: "", query: "", regex: false } as const;
    const seqs = (filter: Parameters<typeof filterEvents>[1]) =>
      filterEvents(events, filter).map((e) => e.seq);
    expect(seqs({ ...all, direction: "sent" })).toEqual([2]);
    expect(seqs({ ...all, query: "SAL" })).toEqual([2]);
    expect(seqs({ ...all, query: '"n":[23]', regex: true })).toEqual([3]);
    expect(seqs({ ...all, query: "(", regex: true })).toEqual([]);
  });

  it("calcule débit et latence, assemble les fragments", () => {
    const events = [event(0), event(10), event(20, { latencyMs: 4 })];
    expect(rates(events)).toEqual({ messages: 1.5, bytes: 15, latency: 4 });
    const part = (seq: number, text: string) =>
      event(seq, { text: JSON.stringify({ choices: [{ delta: { content: text } }] }) });
    const stream = [part(1, "Bon"), part(2, "jour"), event(3, { text: "[DONE]" })];
    expect(assemble(stream, "$.choices[0].delta.content")).toBe("Bonjour");
  });

  it("montre un contenu binaire en hexadécimal et lit le code de fermeture", () => {
    const binary = event(1, { text: btoa("AB"), binary: true, kind: "binary" });
    expect(contentOf(binary, "hex")).toContain("41 42");
    expect(closeCode(event(2, { kind: "close", detail: '{"code":1008}' }))).toBe(1008);
  });

  it("écrit une option, puis retire le groupe devenu vide", () => {
    const written = writePath({ url: "" }, "correlation.jsonRpc", true);
    expect(written).toEqual({
      url: "",
      correlation: { request: "$.id", response: "$.id", jsonRpc: true },
    });
    expect(writePath(written, "correlation.jsonRpc", undefined)).toEqual({ url: "" });
    // STOMP reste allumé sans aucune option.
    const stomp = writePath({ url: "" }, "stomp.login", "guest");
    expect(writePath(stomp, "stomp.login", undefined)).toEqual({ url: "", stomp: {} });
  });
});

describe("vue WebSocket", () => {
  stubLayout();

  it("se connecte, envoie le message, affiche la réponse et se déconnecte", async () => {
    const chat = entry("ws", "Chat");
    let update: (update: LiveUpdate) => void = () => {};
    const realtimeSend = vi.fn(async () => 1);
    const realtimeClose = vi.fn(async () => {});
    const { user } = setup({
      ...fakeTrees({ C1: [chat] }).transport,
      ...fakeRequests({
        [chat.path]: {
          format: 1,
          id: "id-chat",
          name: "Chat",
          url: "wss://example.test/ws",
          messages: [{ name: "salut", type: "json", content: '{"a":1}' }],
        },
      }).transport,
      realtimeOpen: async (_collection, _path, _request, _replay, onUpdate) => {
        update = onUpdate;
        return 7;
      },
      realtimeSend,
      realtimeClose,
    });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    await user.click(within(tree).getByRole("treeitem", { name: /Chat/ }));
    // Premier affichage : le module est chargé à la demande.
    const connect = await screen.findByRole("button", { name: "Connect" }, { timeout: 10_000 });
    await user.click(connect);
    const send = screen.getByRole("button", { name: "Send" });
    expect((send as HTMLButtonElement).disabled).toBe(true);
    act(() => update({ event: "state", state: "open", attempt: 0 }));
    expect(screen.getByText("Connected")).toBeTruthy();
    await user.click(send);
    expect(realtimeSend).toHaveBeenCalledWith(7, {
      kind: "message",
      value: { name: "salut", type: "json", content: '{"a":1}' },
    });
    act(() => update({ event: "events", events: [event(1, { text: '{"pong":true}' })] }));
    await user.click(await screen.findByRole("option", { name: /pong/ }));
    const detail = await screen.findByRole("textbox", { name: "Selected message" });
    expect(detail.textContent).toContain('"pong": true');
    await user.click(screen.getByRole("button", { name: "Disconnect" }));
    expect(realtimeClose).toHaveBeenCalledWith(7, 1000, "");
  }, 20_000);
});

describe("vue STOMP", () => {
  stubLayout();

  it("s'active, s'abonne, envoie à une destination et accuse à la main", async () => {
    const broker = entry("ws", "Broker");
    let update: (update: LiveUpdate) => void = () => {};
    const realtimeSend = vi.fn(async () => 1);
    const { user } = setup({
      ...fakeTrees({ C1: [broker] }).transport,
      ...fakeRequests({
        [broker.path]: { format: 1, id: "id-b", name: "Broker", url: "wss://example.test/ws" },
      }).transport,
      realtimeOpen: async (_collection, _path, _request, _replay, onUpdate) => {
        update = onUpdate;
        return 7;
      },
      realtimeSend,
    });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    await user.click(within(tree).getByRole("treeitem", { name: /Broker/ }));
    const toggle = await screen.findByRole("checkbox", { name: "STOMP" }, { timeout: 10_000 });
    expect(screen.queryByRole("tab", { name: "Subscriptions" })).toBeNull();
    await user.click(toggle);
    await user.type(screen.getByRole("textbox", { name: "Destination" }), "/app/a");
    await user.click(screen.getByRole("button", { name: "Connect" }));
    act(() => update({ event: "state", state: "open", attempt: 0 }));
    await user.click(screen.getByRole("button", { name: "Send" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, {
      kind: "message",
      value: { type: "text", content: "", destination: "/app/a" },
    });
    await user.click(screen.getByRole("tab", { name: "Subscriptions" }));
    await user.click(await screen.findByRole("button", { name: /Add/ }));
    await user.type(screen.getByRole("textbox", { name: "Destination" }), "/queue/a");
    const mode = screen.getByRole("combobox", { name: "Acknowledgement" });
    await user.selectOptions(mode, "client");
    await user.click(screen.getByRole("checkbox", { name: "Acknowledge on receipt" }));
    await user.click(screen.getByRole("button", { name: "Subscribe" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, {
      kind: "subscribe",
      value: { destination: "/queue/a", ack: "client", autoAck: false },
    });
    act(() => update({ event: "events", events: [event(9, { name: "/queue/a" })] }));
    const journal = await screen.findByRole("listbox", { name: "Message log" });
    await user.click(within(journal).getByRole("option", { name: /queue/ }));
    await user.click(await screen.findByRole("button", { name: "Reject" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, { kind: "nack", value: 9 });
  }, 20_000);
});

describe("réponse en flux", () => {
  stubLayout();

  it("bascule une requête ordinaire vers le journal, puis montre aussi le body", async () => {
    let emit: (event: ExecEvent) => void = () => {};
    const context = setup({
      requestSend: async (_collection, _path, _request, _save, onEvent) => {
        emit = onEvent;
        return 3;
      },
    });
    await openRequest(context);
    await context.user.click(screen.getByRole("button", { name: "Send" }));
    act(() => emit({ event: "stream", events: [event(1), event(2)], text: "" }));
    const journal = await screen.findByRole(
      "listbox",
      { name: "Message log" },
      { timeout: 10_000 },
    );
    expect(within(journal).getAllByRole("option")).toHaveLength(2);
    expect(screen.getByText("Receiving events…")).toBeTruthy();
    act(() => emit({ event: "cancelled" }));
    // Interrompre garde ce qui est arrivé.
    expect(screen.getAllByRole("option", { name: /"n":2/ })).toHaveLength(1);
  }, 20_000);
});
