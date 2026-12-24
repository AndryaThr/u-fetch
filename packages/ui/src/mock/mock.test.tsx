import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { MockStatus } from "../bindings";
import { openRequest, setup, stubLayout, health } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";

stubLayout();

const status = (collectionId: string): MockStatus => ({
  collectionId,
  info: {
    url: "http://127.0.0.1:4055",
    host: "127.0.0.1",
    port: 4055,
    record: null,
    routes: 3,
    rules: 1,
    realtime: 0,
    requests: 1,
  },
});

async function openMock(context: ReturnType<typeof setup>) {
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "Mock server" }));
  return screen.findByRole("dialog");
}

describe("serveur de mock (plan 55)", () => {
  it("démarre, montre le journal, puis s'arrête", async () => {
    let running: MockStatus | null = null;
    const mockStart = vi.fn<Transport["mockStart"]>().mockImplementation(async (id) => {
      running = status(id);
      return running;
    });
    const mockStop = vi.fn<Transport["mockStop"]>().mockImplementation(async () => {
      running = null;
    });
    const context = setup({
      mockStart,
      mockStop,
      mockInfo: async () => running,
      mockRequests: async () => [
        {
          seq: 1,
          at: 0,
          method: "GET",
          path: "/users/42",
          query: "full=1",
          status: 200,
          source: "example:ok",
          durationMs: 0.4,
          bytes: 12,
          body: null,
        },
      ],
    });
    const { user } = context;
    const dialog = await openMock(context);
    const port = within(dialog).getByLabelText(/^Port/);
    await user.clear(port);
    expect(within(dialog).getByRole<HTMLButtonElement>("button", { name: "Start" }).disabled).toBe(
      true,
    );
    await user.type(port, "4055");
    const host = within(dialog).getByLabelText("Listening interface");
    await user.clear(host);
    await user.type(host, "0.0.0.0");
    expect(within(dialog).getByText(/reachable from other machines/)).toBeTruthy();
    await user.type(
      within(dialog).getByLabelText("Real API to record (optional)"),
      "https://api.test",
    );
    await user.click(within(dialog).getByRole("button", { name: "Start" }));
    expect(await within(dialog).findByText("http://127.0.0.1:4055")).toBeTruthy();
    expect(mockStart).toHaveBeenCalledWith("C1", 4055, "0.0.0.0", "https://api.test");
    expect(await within(dialog).findByText("/users/42?full=1")).toBeTruthy();
    expect(await axeViolations(dialog)).toEqual([]);

    await user.click(within(dialog).getByRole("button", { name: "Stop" }));
    expect(await within(dialog).findByRole("button", { name: "Start" })).toBeTruthy();
    expect(mockStop).toHaveBeenCalledTimes(1);
  });

  it("prévient quand le mock d'une autre collection tourne et montre l'échec", async () => {
    const context = setup({ mockInfo: async () => status("C9") });
    const dialog = await openMock(context);
    expect(await within(dialog).findByText(/The mock of “C9” is running/)).toBeTruthy();
    await context.user.click(within(dialog).getByRole("button", { name: "Start" }));
    expect((await within(dialog).findByRole("alert")).textContent).toMatch(/127\.0\.0\.1:4011/);
  });
});

it("fait du schéma de la réponse une attente de la requête (plan 54)", async () => {
  const schema = { type: "object", required: ["id"] };
  const responseSchema = vi.fn<Transport["responseSchema"]>().mockResolvedValue(schema);
  const context = setup({
    responseSchema,
    requestSend: async (_collectionId, _path, _request, onEvent) => {
      const headers = [{ name: "Content-Type", value: "application/json" }];
      const meta = { status: 200, reason: "", headers, size: 8, timings: {}, setCookies: [] };
      queueMicrotask(() => onEvent({ event: "done", meta } as never));
      return 1;
    },
  });
  const { user, requests } = context;
  await openRequest(context);
  await user.click(screen.getByRole("button", { name: "Send" }));
  await user.click(await screen.findByRole("button", { name: "JSONPath" }));
  await user.click(screen.getByRole("button", { name: "Generate an assertion" }));
  await user.click(await screen.findByRole("menuitem", { name: "Schema of the whole response" }));
  await waitFor(() =>
    expect(requests.files.get(health.path)).toMatchObject({ expect: { schema } }),
  );
  expect(responseSchema).toHaveBeenCalledWith(1);

  await user.click(screen.getByRole("button", { name: "Generate an assertion" }));
  await user.click(await screen.findByRole("menuitem", { name: "Stop expecting a schema" }));
  await waitFor(() => expect(requests.files.get(health.path)).not.toHaveProperty("expect.schema"));
});
