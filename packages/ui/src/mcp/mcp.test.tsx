import { screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Event as RealtimeEvent, LiveUpdate } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { entry, fakeRequests, fakeTrees } from "../testing";
import { catalogOf } from "./catalog";

const event = (
  seq: number,
  direction: "sent" | "received",
  name: string,
  body: unknown,
  replyTo?: number,
): RealtimeEvent => ({
  seq,
  direction,
  at: seq,
  kind: "text",
  name,
  size: 1,
  binary: false,
  text: JSON.stringify(body),
  replyTo,
});

const tool = (name: string) => ({
  name,
  description: `Outil ${name}`,
  inputSchema: {
    type: "object",
    properties: {
      city: { type: "string" },
      unit: { type: "string", enum: ["c", "f"] },
      days: { type: "integer" },
      place: { type: "object", properties: { zip: { type: "string" } } },
      tags: { type: "array", items: { type: "string" } },
    },
    required: ["city"],
  },
});

describe("catalogue MCP", () => {
  it("réunit les pages d'une liste et la recommence à la demande", () => {
    const page = [
      event(1, "sent", "tools/list", { params: {} }),
      event(2, "received", "tools/list", { result: { tools: [tool("a")], nextCursor: "2" } }, 1),
    ];
    expect(catalogOf(page).next.get("tools/list")).toBe("2");
    const whole = [
      ...page,
      event(3, "sent", "tools/list", { params: { cursor: "2" } }),
      event(4, "received", "tools/list", { result: { tools: [tool("b")] } }, 3),
    ];
    expect(catalogOf(whole).items.map((item) => item.target)).toEqual(["a", "b"]);
    expect(catalogOf(whole).next.size).toBe(0);
    const again = [
      ...whole,
      event(5, "sent", "tools/list", { params: {} }),
      event(6, "received", "tools/list", { result: { tools: [tool("c")] } }, 5),
    ];
    expect(catalogOf(again).items.map((item) => item.target)).toEqual(["c"]);
  });
});

describe("vue MCP", () => {
  stubLayout();

  it("liste à l'ouverture, remplit le formulaire et appelle", async () => {
    const client = entry("mcp", "Agent");
    const realtimeSend = vi.fn(async () => 1);
    const collectionTrust = vi.fn(async () => ({}) as never);
    const requests = fakeRequests({
      [client.path]: { format: 1, id: "id-mcp", name: "Agent", transport: "stdio", command: "npx" },
    });
    let update: (update: LiveUpdate) => void = () => {};
    let refused = true;
    const { user } = setup({
      ...fakeTrees({ C1: [client] }).transport,
      ...requests.transport,
      collectionTrust,
      realtimeOpen: async (_collection, _path, _request, _replay, onUpdate) => {
        if (refused) throw { code: "mcp-untrusted", args: {} };
        update = onUpdate;
        return 7;
      },
      realtimeSend,
    });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    await user.click(within(tree).getByRole("treeitem", { name: /Agent/ }));
    const connect = await screen.findByRole("button", { name: "Connect" }, { timeout: 10_000 });
    expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Server command" }).value).toBe(
      "npx",
    );
    expect(screen.queryByRole("tab", { name: "Headers" })).toBeNull();

    // Collection pas encore approuvée : le programme ne part pas sans accord.
    await user.click(connect);
    refused = false;
    await user.click(await screen.findByRole("button", { name: "Approve this collection" }));
    expect(collectionTrust).toHaveBeenCalledWith("C1", true);

    await user.click(screen.getByRole("button", { name: "Connect" }));
    const body = JSON.stringify({ capabilities: { tools: {} } });
    act(() =>
      update({
        event: "state",
        state: "open",
        attempt: 0,
        handshake: {
          url: "npx",
          status: 0,
          reason: "",
          requestHeaders: [],
          headers: [],
          body,
          protocol: "2025-11-25",
          compressed: false,
          timings: {} as never,
          remoteIp: null,
        },
      }),
    );
    await waitFor(() =>
      expect(realtimeSend).toHaveBeenCalledWith(7, {
        kind: "message",
        value: { type: "json", content: '{"method":"tools/list","params":{}}' },
      }),
    );
    expect(realtimeSend).toHaveBeenCalledTimes(1);
    act(() =>
      update({
        event: "events",
        events: [
          event(1, "sent", "tools/list", { params: {} }),
          event(2, "received", "tools/list", { result: { tools: [tool("weather")] } }, 1),
        ],
      }),
    );
    await user.click(await screen.findByRole("button", { name: "weather" }));
    await user.type(await screen.findByRole("textbox", { name: "city *" }), "Oslo");
    await user.selectOptions(screen.getByRole("combobox", { name: "unit" }), "f");
    await user.type(screen.getByRole("textbox", { name: "days" }), "12");
    await user.type(screen.getByRole("textbox", { name: "place.zip" }), "9");
    expect(screen.queryByRole("textbox", { name: "tags" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Call" }));
    const { value } = (realtimeSend.mock.lastCall as unknown as [number, { value: never }])[1] as {
      value: { arguments: string; target: string };
    };
    expect(value).toMatchObject({ name: "weather", kind: "tool", target: "weather" });
    expect(JSON.parse(value.arguments)).toEqual({
      city: "Oslo",
      unit: "f",
      days: 12,
      place: { zip: "9" },
    });
  }, 20_000);
});
