import { CompletionContext } from "@codemirror/autocomplete";
import { json } from "@codemirror/lang-json";
import { EditorState } from "@codemirror/state";
import { screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Event as RealtimeEvent, GrpcService, LiveUpdate } from "../bindings";
import { completeJson, type JsonSchema } from "../editor/jsonSchema";
import { setup, stubLayout } from "../testApp";
import { entry, fakeRequests, fakeTrees } from "../testing";
import type { Transport } from "../transport";

const SCHEMA: JsonSchema = {
  $ref: "#/$defs/o.Order",
  $defs: {
    "o.Order": {
      type: "object",
      properties: {
        id: { type: "string", description: "Numéro" },
        open: { type: "boolean" },
        state: { type: "string", enum: ["NEW", "PAID"] },
        lines: { type: "array", items: { $ref: "#/$defs/o.Line" } },
        prices: { type: "object", additionalProperties: { $ref: "#/$defs/o.Line" } },
      },
    },
    "o.Line": { type: "object", properties: { sku: { type: "string" } } },
  },
};

/** Propositions à la position `|`, comme après Ctrl+Espace. */
function offered(text: string) {
  const pos = text.indexOf("|");
  const state = EditorState.create({ doc: text.replace("|", ""), extensions: [json()] });
  const result = completeJson(new CompletionContext(state, pos, true), SCHEMA);
  return result?.options.map(({ label }) => label);
}

describe("complétion JSON d'après un schéma", () => {
  it("propose les clés de l'objet, sans celles déjà écrites", () => {
    expect(offered('{ "id": "1", | }')).toEqual(['"open"', '"state"', '"lines"', '"prices"']);
    expect(offered('{ "o|" }')).toContain('"open"');
  });
  it("suit les références, les tableaux et les dictionnaires", () => {
    expect(offered('{ "lines": [{ "|" }] }')).toEqual(['"sku"']);
    expect(offered('{ "prices": { "eur": { | } } }')).toEqual(['"sku"']);
  });
  it("propose les valeurs admises", () => {
    expect(offered('{ "state": | }')).toEqual(['"NEW"', '"PAID"']);
    expect(offered('{ "state": "|" }')).toEqual(['"NEW"', '"PAID"']);
    expect(offered('{ "open": | }')).toEqual(["true", "false"]);
    expect(offered('{ "id": "|" }')).toBeUndefined();
  });
});

const SERVICES: GrpcService[] = [
  {
    name: "orders.v1.OrderService",
    methods: [
      { name: "GetOrder", doc: null, clientStreaming: false, serverStreaming: false },
      { name: "Chat", doc: null, clientStreaming: true, serverStreaming: true },
    ],
  },
];

async function openCall(file: Record<string, unknown>, transport: Partial<Transport>) {
  const call = entry("grpc", "Order");
  let update: (update: LiveUpdate) => void = () => {};
  const { user } = setup({
    ...fakeTrees({ C1: [call] }).transport,
    ...fakeRequests({
      [call.path]: {
        format: 1,
        id: "id-order",
        name: "Order",
        url: "127.0.0.1:50051",
        service: "",
        method: "",
        ...file,
      },
    }).transport,
    realtimeOpen: async (_collection, _path, _request, _replay, onUpdate) => {
      update = onUpdate;
      return 7;
    },
    ...transport,
  });
  await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  await user.click(within(tree).getByRole("treeitem", { name: /Order/ }));
  await screen.findByRole("button", { name: "Call" }, { timeout: 10_000 });
  return { user, emit: (value: LiveUpdate) => act(() => update(value)) };
}

describe("vue gRPC", () => {
  stubLayout();

  it("interroge le serveur, choisit une méthode, l'appelle et montre l'erreur détaillée", async () => {
    const grpcDescribe = vi.fn(async (_c: string, _p: string, _r: unknown, reflect: boolean) =>
      reflect ? SERVICES : null,
    );
    const { user, emit } = await openCall(
      {},
      { grpcDescribe, grpcMessage: async () => ({ sample: '{"id":""}', schema: SCHEMA as never }) },
    );
    // Rien n'est demandé au serveur sans une action.
    expect(grpcDescribe.mock.calls.every(([, , , reflect]) => !reflect)).toBe(true);
    await user.click(screen.getByRole("button", { name: "Ask the server" }));
    await user.selectOptions(
      await screen.findByRole("combobox", { name: "Service" }),
      "orders.v1.OrderService",
    );
    await user.selectOptions(screen.getByRole("combobox", { name: "Method" }), "GetOrder");
    expect(screen.getByText("Unary: one message, one reply.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "End sending" })).toBeNull();
    const sample = screen.getByRole("button", { name: "Example message" });
    await waitFor(() => expect((sample as HTMLButtonElement).disabled).toBe(false));
    await user.click(sample);
    expect(screen.getByRole("textbox", { name: "Message content" }).textContent).toContain('"id"');

    await user.click(screen.getByRole("button", { name: "Call" }));
    const status: RealtimeEvent = {
      seq: 1,
      direction: "received",
      at: 1,
      kind: "status",
      name: "status",
      size: 0,
      binary: false,
      text: JSON.stringify({
        code: 5,
        name: "NOT_FOUND",
        message: "no order",
        details: [{ "@type": "type.googleapis.com/google.rpc.ErrorInfo", reason: "GONE" }],
      }),
    };
    emit({ event: "events", events: [status] });
    const shown = await screen.findByRole("region", { name: "gRPC status" });
    expect(shown.textContent).toContain("5 NOT_FOUND · no order");
    expect(shown.textContent).toContain('"reason": "GONE"');
  }, 20_000);

  it("envoie les messages d'un flux un par un, puis termine l'envoi", async () => {
    const realtimeSend = vi.fn(async () => 1);
    const { user, emit } = await openCall(
      {
        proto: "protos/orders.proto",
        service: "orders.v1.OrderService",
        method: "Chat",
        message: '{"text":"a"}',
      },
      { grpcDescribe: async () => SERVICES, realtimeSend },
    );
    const end = await screen.findByRole("button", { name: "End sending" });
    expect((end as HTMLButtonElement).disabled).toBe(true);
    await user.click(screen.getByRole("button", { name: "Call" }));
    emit({ event: "state", state: "open", attempt: 0 });
    await user.click(screen.getByRole("button", { name: "Send" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, {
      kind: "message",
      value: { type: "json", content: '{"text":"a"}' },
    });
    await user.click(end);
    expect(realtimeSend).toHaveBeenLastCalledWith(7, { kind: "end", value: null });
    // Un message gardé dans le fichier part seul : plus d'envoi à la main.
    await user.click(screen.getByRole("button", { name: "Add a message" }));
    expect((end as HTMLButtonElement).disabled).toBe(true);
    expect(screen.getByText(/sent in order/)).toBeTruthy();
  }, 20_000);
});
