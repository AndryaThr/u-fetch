import { screen, waitFor, within } from "@testing-library/react";
import { act } from "react";
import { describe, expect, it, vi } from "vitest";
import type { Event as RealtimeEvent, LiveUpdate } from "../bindings";
import { filterEvents } from "../realtime/live";
import { setup, stubLayout } from "../testApp";
import { entry, fakeRequests, fakeTrees } from "../testing";

const received = (seq: number, name: string): RealtimeEvent => ({
  seq,
  direction: "received",
  at: seq,
  kind: "text",
  name,
  size: 1,
  binary: false,
  text: "x",
});

describe("journal MQTT", () => {
  it("filtre par topic, jokers compris", () => {
    const events = ["maison/cave/temp", "maison/temp", "maison", "jardin/temp"].map((name, i) =>
      received(i, name),
    );
    const names = (query: string) =>
      filterEvents(events, { direction: "all", kind: "", query, regex: false }).map((e) => e.name);
    expect(names("maison/+/temp")).toEqual(["maison/cave/temp"]);
    expect(names("+/temp")).toEqual(["maison/temp", "jardin/temp"]);
    expect(names("maison/#")).toEqual(["maison/cave/temp", "maison/temp", "maison"]);
  });
});

describe("vue MQTT", () => {
  stubLayout();

  it("publie, s'abonne à chaud et coupe sans prévenir le broker", async () => {
    const client = entry("mqtt", "Sensors");
    const realtimeSend = vi.fn(async () => 1);
    const realtimeClose = vi.fn(async () => {});
    const requests = fakeRequests({
      [client.path]: {
        format: 1,
        id: "id-mqtt",
        name: "Sensors",
        broker: "mqtt://127.0.0.1:1883",
        subscriptions: [{ topic: "sensors/#", qos: 1 }],
        publishes: [{ name: "on", topic: "devices/1", payload: "1" }],
        will: { topic: "status" },
      },
    });
    let update: (update: LiveUpdate) => void = () => {};
    const { user } = setup({
      ...fakeTrees({ C1: [client] }).transport,
      ...requests.transport,
      realtimeOpen: async (_collection, _path, _request, _replay, onUpdate) => {
        update = onUpdate;
        return 7;
      },
      realtimeSend,
      realtimeClose,
    });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    await user.click(within(tree).getByRole("treeitem", { name: /Sensors/ }));
    const publish = await screen.findByRole("button", { name: "Publish" }, { timeout: 10_000 });
    expect((publish as HTMLButtonElement).disabled).toBe(true);
    expect(screen.queryByRole("button", { name: "Cut" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Connect" }));
    act(() => update({ event: "state", state: "open", attempt: 0 }));

    await user.selectOptions(screen.getByRole("combobox", { name: "Quality of service" }), "2");
    await user.click(screen.getByRole("checkbox", { name: "Retain" }));
    await waitFor(() => expect((publish as HTMLButtonElement).disabled).toBe(false));
    await user.click(publish);
    expect(realtimeSend).toHaveBeenLastCalledWith(7, {
      kind: "publish",
      value: { name: "on", topic: "devices/1", payload: "1", qos: 2, retain: true },
    });

    await user.click(screen.getByRole("tab", { name: /Subscriptions/ }));
    await user.click(await screen.findByRole("button", { name: "Subscribe" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, {
      kind: "subscribe",
      value: { topic: "sensors/#", qos: 1 },
    });
    await user.click(screen.getByRole("button", { name: "Unsubscribe" }));
    expect(realtimeSend).toHaveBeenLastCalledWith(7, { kind: "unsubscribe", value: "sensors/#" });

    await user.click(screen.getByRole("button", { name: "Cut" }));
    expect(realtimeClose).toHaveBeenCalledWith(7, 4000, "");
  }, 20_000);
});
