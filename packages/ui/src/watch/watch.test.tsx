import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { WatchEvent, WatchRecord } from "../bindings";
import { setup, stubLayout } from "../testApp";
import type { Transport } from "../transport";

stubLayout();

function record(id: string, passed: boolean): WatchRecord {
  return {
    runId: id,
    startedAt: 1_700_000_000_000,
    durationMs: 12,
    summary: {
      iterations: 1,
      requests: 1,
      passed: passed ? 1 : 0,
      failed: passed ? 0 : 1,
      skipped: 0,
      tests: 1,
      failedTests: passed ? 0 : 1,
      stopped: false,
    },
    tests: [
      {
        name: "Echo › expect.status",
        passed,
        skipped: false,
        error: passed ? null : "expected status 200, got 500",
      },
    ],
    regressions: passed ? [] : ["Echo › expect.status"],
    error: null,
  };
}

async function openWatch(context: ReturnType<typeof setup>) {
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "Watch mode" }));
  return screen.findByRole("dialog");
}

describe("mode watch (plan 40)", () => {
  it("configure, montre le dernier résultat, la tendance et le toast de régression", async () => {
    let emit: ((event: WatchEvent) => void) | undefined;
    const watchStart = vi
      .fn<Transport["watchStart"]>()
      .mockImplementation(async (_id, _run, onEvent) => {
        emit = onEvent;
        return "W1";
      });
    const watchStop = vi.fn<Transport["watchStop"]>().mockResolvedValue();
    const watchHistory = vi.fn<Transport["watchHistory"]>().mockResolvedValue([record("R1", true)]);
    const context = setup({ watchStart, watchStop, watchHistory });
    const dialog = await openWatch(context);
    const { user } = context;

    // Historique relu à l’ouverture : dernier résultat et tendance.
    expect(await within(dialog).findByText("1 runs, 0 failed.")).toBeTruthy();
    expect(watchHistory.mock.lastCall?.[1]).toEqual({ kind: "folder", path: "collection" });

    await user.click(within(dialog).getByRole("button", { name: "Start watching" }));
    await waitFor(() => expect(watchStart).toHaveBeenCalledTimes(1));
    expect(watchStart.mock.lastCall?.[0]).toBe("C1");
    expect(watchStart.mock.lastCall?.[1]).toMatchObject({
      target: { kind: "folder", path: "collection" },
      triggers: { collection: true, paths: [], interval: null },
      debounce: 300,
    });
    expect(within(dialog).getByRole("status").textContent).toContain("Running");

    await act(async () => {
      emit!({ event: "runStarted", runId: "R2", startedAt: 1, runs: 2 });
      emit!({ event: "runFinished", record: record("R2", false) });
      emit!({ event: "regression", runId: "R2", tests: ["Echo › expect.status"] });
    });
    expect(await screen.findByText("Regression: Echo › expect.status")).toBeTruthy();
    expect(within(dialog).getByText(/expected status 200, got 500/)).toBeTruthy();
    expect(within(dialog).getByText("2 runs, 1 failed.")).toBeTruthy();

    await user.click(within(dialog).getByRole("button", { name: "Stop" }));
    await waitFor(() => expect(watchStop).toHaveBeenCalledWith("W1"));
    expect(await within(dialog).findByRole("button", { name: "Start watching" })).toBeTruthy();

    // Choisir une requête transmet sa cible au cœur ; le chemin externe et
    // l’intervalle passent aussi.
    await user.selectOptions(
      within(dialog).getByLabelText("Target"),
      "request|collection/health.req.yaml",
    );
    await waitFor(() =>
      expect(watchHistory.mock.lastCall?.[1]).toEqual({
        kind: "request",
        path: "collection/health.req.yaml",
      }),
    );
    await user.type(
      within(dialog).getByLabelText("External paths to watch (one per line)"),
      "/tmp/src",
    );
    await user.type(within(dialog).getByLabelText("Interval (seconds, empty: none)"), "10");
    watchStart.mockImplementationOnce(async () => "W2");
    await user.click(within(dialog).getByRole("button", { name: "Start watching" }));
    await waitFor(() => expect(watchStart).toHaveBeenCalledTimes(2));
    expect(watchStart.mock.lastCall?.[1]).toMatchObject({
      target: { kind: "request", path: "collection/health.req.yaml" },
      triggers: { collection: true, paths: ["/tmp/src"], interval: 10000 },
    });
    await within(dialog).findByRole("button", { name: "Stop" });
    // Fermer le panneau arrête la surveillance en cours.
    await user.click(within(dialog).getByRole("button", { name: "Close" }));
    await waitFor(() => expect(watchStop).toHaveBeenCalledWith("W2"));
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("affiche l’erreur du cœur quand le démarrage échoue", async () => {
    const watchStart = vi.fn<Transport["watchStart"]>().mockRejectedValue({
      code: "watch-no-triggers",
      args: {},
    });
    const context = setup({ watchStart });
    const dialog = await openWatch(context);
    await context.user.click(within(dialog).getByRole("button", { name: "Start watching" }));
    expect(
      await within(dialog).findByText(
        "Watch mode has no trigger: watch the collection, a path, or set an interval.",
      ),
    ).toBeTruthy();
  });
});
