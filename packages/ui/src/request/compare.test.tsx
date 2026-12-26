import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Change, EnvironmentsState, HistoryRow } from "../bindings";
import { openRequest, setup, stubLayout } from "../testApp";
import { fakeVariables } from "../testing";
import type { Transport } from "../transport";

stubLayout();

const row: HistoryRow = {
  id: 7,
  execId: 1,
  collectionId: "C1",
  itemId: "id-health",
  origin: null,
  sentAt: 1_700_000_000_000,
  method: "GET",
  url: "https://example.test/health",
  host: "example.test",
  status: 200,
  durationMs: 12,
  size: 42,
  bodyTruncated: false,
};

const change: Change = {
  path: "$['timestamp']",
  field: "$['timestamp']",
  name: null,
  rest: "",
  kind: "modified",
  before: "1",
  after: "2",
  patch: null,
  additions: 0,
  deletions: 0,
};

describe("comparaison de réponses", () => {
  it("compare la réponse courante à l'historique et mémorise un chemin ignoré", async () => {
    const historyQuery = vi.fn<Transport["historyQuery"]>().mockResolvedValue([row]);
    const responseDiff = vi
      .fn<Transport["responseDiff"]>()
      .mockImplementation(async (_collectionId, _a, _b, _ignores, _byId, onChange) => {
        onChange(change);
        return { format: "json", changes: 1 };
      });
    const responseDiffIgnores = vi.fn<Transport["responseDiffIgnores"]>().mockResolvedValue([]);
    const responseDiffIgnoreAdd = vi
      .fn<Transport["responseDiffIgnoreAdd"]>()
      .mockResolvedValue([change.path]);
    const context = setup({
      historyQuery,
      responseDiff,
      responseDiffIgnores,
      responseDiffIgnoreAdd,
    });
    await context.user.click(await openRequest(context));
    await context.user.keyboard("{Control>}{Enter}{/Control}");
    await screen.findByText("200 OK");
    await context.user.click(screen.getByRole("button", { name: "Compare…" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(responseDiffIgnores).toHaveBeenCalled());
    await context.user.click(within(dialog).getByRole("button", { name: "Compare" }));
    expect(await within(dialog).findByText(change.path)).toBeTruthy();
    expect(responseDiff.mock.calls[0]?.[3]).toEqual([]);
    await context.user.click(within(dialog).getByRole("button", { name: "Ignore this path" }));
    await waitFor(() =>
      expect(responseDiffIgnoreAdd).toHaveBeenCalledWith("C1", "id-health", change.path),
    );
  });

  it("envoie la requête sur chaque environnement et compare à la référence", async () => {
    const variables = fakeVariables({
      environments: [
        {
          id: "E1",
          name: "Dev",
          color: null,
          protected: false,
          active: false,
          path: "environments/dev.yaml",
          draft: {},
          variables: [],
        },
        {
          id: "E2",
          name: "Staging",
          color: null,
          protected: false,
          active: false,
          path: "environments/staging.yaml",
          draft: {},
          variables: [],
        },
      ] satisfies EnvironmentsState["environments"],
    });
    const matrixSend = vi
      .fn<Transport["matrixSend"]>()
      .mockImplementation(async (_collectionId, _requestId, envIds, onEvent) => {
        queueMicrotask(() => {
          envIds.forEach((envId, index) => {
            onEvent({
              envId,
              index,
              event: {
                event: "done",
                meta: {
                  status: 200,
                  reason: "OK",
                  version: "HTTP/1.1",
                  headers: [],
                  size: 12,
                  timings: {
                    namelookup: 0,
                    connect: 0,
                    appconnect: 0,
                    pretransfer: 0,
                    starttransfer: 0,
                    total: 500,
                  },
                  remoteIp: null,
                  url: "",
                  redirects: 0,
                  onDisk: false,
                  compressedSize: null,
                  setCookies: [],
                  fileName: "response.bin",
                  restarted: false,
                  tlsUnverified: false,
                },
              },
            });
          });
        });
        return envIds.map((_, index) => 10 + index);
      });
    const responseDiff = vi
      .fn<Transport["responseDiff"]>()
      .mockImplementation(async () => ({ format: "json" as const, changes: 0 }));
    const context = setup({
      ...variables.transport,
      matrixSend,
      responseDiff,
    });
    await context.user.click(await openRequest(context));
    await context.user.click(screen.getByRole("button", { name: "Environment matrix" }));
    const dialog = await screen.findByRole("dialog");
    expect(
      (within(dialog).getByRole("checkbox", { name: /Dev/ }) as HTMLInputElement).checked,
    ).toBe(true);
    expect(
      (within(dialog).getByRole("checkbox", { name: /Staging/ }) as HTMLInputElement).checked,
    ).toBe(true);
    await context.user.click(
      within(dialog).getByRole("button", { name: "Send to each environment" }),
    );
    await waitFor(() =>
      expect(matrixSend).toHaveBeenCalledWith(
        "C1",
        "id-health",
        ["E1", "E2"],
        expect.any(Function),
      ),
    );
    await waitFor(() => expect(responseDiff).toHaveBeenCalled());
    expect(await within(dialog).findByText("Same response as the reference.")).toBeTruthy();
    expect(within(dialog).getByText("Reference")).toBeTruthy();
  });
});
