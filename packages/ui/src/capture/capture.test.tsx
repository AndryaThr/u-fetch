import { screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { Capture, CaptureStatus, ImportSummary } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";

stubLayout();

const capture = (id: number, change: Partial<Capture> = {}): Capture => ({
  id,
  startedAt: 0,
  durationMs: 12,
  method: "GET",
  url: `https://shop.test/items/${id}`,
  httpVersion: "HTTP/2.0",
  status: 200,
  state: "done",
  kind: "http",
  contentType: "application/json",
  requestSize: 0,
  responseSize: 20,
  error: null,
  ...change,
});

const summary: ImportSummary = {
  name: "capture",
  format: "har",
  requests: 1,
  collections: 1,
  nodes: [{ kind: "request", depth: 0, name: "GET /items/2", method: "GET" }],
  environments: ["capture"],
  automations: [],
  files: [],
  secrets: 1,
  approximations: [],
  ignored: [],
  missing: [],
};

async function openCapture(overrides: Partial<Transport>) {
  const context = setup(overrides);
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "Capture proxy" }));
  return { ...context, dialog: await screen.findByRole("dialog") };
}

it("capture, montre le détail, puis importe seulement les échanges choisis", async () => {
  let status: CaptureStatus = { url: null, caInstalled: false };
  const all = [
    capture(3, { kind: "websocket", url: "wss://shop.test/live", status: 101, state: "open" }),
    capture(2),
    capture(1, { state: "failed", status: null, error: "connection refused" }),
  ];
  const captureList = vi
    .fn<Transport["captureList"]>()
    .mockImplementation(async (query, known) =>
      status.url === null || known === 7
        ? null
        : { revision: 7, total: 3, captures: all.filter((c) => c.url.includes(query.url ?? "")) },
    );
  const captureImport = vi.fn<Transport["captureImport"]>().mockResolvedValue(summary);
  const importApply = vi
    .fn<Transport["importApply"]>()
    .mockResolvedValue({ collections: [], folder: "capture" });
  const { user, dialog } = await openCapture({
    captureStatus: async () => status,
    captureStart: async () => (status = { ...status, url: "http://127.0.0.1:8899" }),
    captureList,
    captureImport,
    importApply,
    captureDetail: async (id) => ({
      capture: all.find((c) => c.id === id)!,
      requestHeaders: [{ name: "authorization", value: "Bearer t" }],
      requestBody: null,
      responseHeaders: [{ name: "content-type", value: "text/plain" }],
      responseBody: { content: "bonjour", binary: false, truncated: true },
      messages: id === 3 ? [{ sent: true, name: null, content: "ping", binary: false }] : [],
    }),
  });
  await user.click(within(dialog).getByRole("button", { name: "Start" }));
  expect(await within(dialog).findByText("http://127.0.0.1:8899")).toBeTruthy();
  const list = await within(dialog).findByRole("list", { name: "Captured exchanges" });
  await waitFor(() => expect(within(list).getAllByRole("listitem")).toHaveLength(3));
  expect(within(list).getByText("failed")).toBeTruthy();

  await user.click(within(list).getByRole("button", { name: /shop\.test\/live/ }));
  const detail = within(dialog).getByRole("region", { name: "Detail" });
  expect(await within(detail).findByText("Cut at the largest recorded size.")).toBeTruthy();
  await user.click(within(detail).getByRole("tab", { name: "Messages" }));
  expect(within(detail).getByText("ping")).toBeTruthy();
  expect(await axeViolations(dialog)).toEqual([]);

  // Un échange choisi puis caché par un filtre n'est pas importé sans le dire.
  await user.click(within(list).getByRole("checkbox", { name: /live/ }));
  await user.click(within(list).getByRole("checkbox", { name: /items\/2/ }));
  expect(within(dialog).getByText("3 of 3 exchange(s), 2 selected")).toBeTruthy();
  await user.type(within(dialog).getByRole("searchbox", { name: "URL" }), "items/2");
  expect(await within(dialog).findByText("1 of 3 exchange(s), 1 selected")).toBeTruthy();
  await user.click(within(dialog).getByRole("button", { name: "Import the selection…" }));
  expect(captureImport).toHaveBeenCalledWith([2]);

  const preview = await screen.findByRole("dialog", { name: "Import" });
  expect(within(preview).getByText("GET /items/2")).toBeTruthy();
  await user.click(within(preview).getByRole("button", { name: "Import" }));
  expect(importApply).toHaveBeenCalledWith("C1", null);
  expect(await screen.findByText(/Imported into .*Shop/)).toBeTruthy();
});

it("n'installe l'autorité qu'après confirmation, et sait la retirer", async () => {
  const captureCaInstall = vi
    .fn<Transport["captureCaInstall"]>()
    .mockResolvedValue({ url: null, caInstalled: true });
  const captureCaUninstall = vi
    .fn<Transport["captureCaUninstall"]>()
    .mockResolvedValue({ url: null, caInstalled: false });
  const { user, dialog } = await openCapture({ captureCaInstall, captureCaUninstall });
  const install = await within(dialog).findByRole("button", { name: "Install in the system" });
  await waitFor(() => expect((install as HTMLButtonElement).disabled).toBe(false));
  await user.click(install);
  expect(captureCaInstall).not.toHaveBeenCalled();
  const confirm = await screen.findByRole("dialog", { name: "HTTPS certificate" });
  expect(within(confirm).getByText(/Every program of your session/)).toBeTruthy();
  await user.click(within(confirm).getByRole("button", { name: "Install in the system" }));
  expect(captureCaInstall).toHaveBeenCalledTimes(1);
  await user.click(await screen.findByRole("button", { name: "Remove from the system" }));
  expect(captureCaUninstall).toHaveBeenCalledTimes(1);

  await user.click(await screen.findByRole("button", { name: "Start" }));
  expect((await screen.findByRole("alert")).textContent).toMatch(/127\.0\.0\.1:8899/);
});
