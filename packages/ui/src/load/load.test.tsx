import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { LoadEvent, LoadReport, LoadState } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";
import { emptyForm, toDraft, toForm } from "./model";

stubLayout();

const total = {
  name: "",
  requests: 1200,
  errors: 3,
  rps: 600,
  bytes: 0,
  latency: { min: 1, mean: 2, p50: 2, p90: 5, p99: 9, max: 12 },
};
const sample = (at: number) => ({ at, active: 10, rps: 600, errors: 0, p50: 2, p99: 9 });
const report = (id: string, extra: Partial<LoadReport> = {}): LoadReport => ({
  format: 1,
  id,
  name: "Peak",
  scenario: "collection",
  label: null,
  startedAt: 0,
  duration: 2000,
  vus: 10,
  rate: null,
  iterations: 1200,
  dropped: 0,
  total,
  requests: [{ ...total, name: "Health" }],
  statuses: { "200": 1197 },
  failures: { "500": 2, "test:status 200": 1 },
  timeline: [sample(1000), sample(2000)],
  realtime: null,
  breaches: [{ metric: "errorRate", value: 0.0025, limit: 0 }],
  stopped: false,
  ...extra,
});

async function openLoad(context: ReturnType<typeof setup>) {
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "Load test" }));
  return screen.findByRole("dialog");
}

describe("test de charge (plan 62)", () => {
  it("lance le brouillon, suit l'avancement, puis compare le rapport", async () => {
    let send: (event: LoadEvent) => void = () => {};
    const loadStart = vi.fn<Transport["loadStart"]>().mockImplementation(async (...args) => {
      send = args[3];
      return "RUN";
    });
    const runCancel = vi.fn<Transport["runCancel"]>().mockResolvedValue();
    const loadCompare = vi.fn<Transport["loadCompare"]>().mockResolvedValue({
      regressions: 1,
      rows: [
        { request: null, metric: "p99", before: 6, after: 9, change: 0.5, regression: true },
        {
          request: null,
          metric: "errorRate",
          before: 0,
          after: 0,
          change: null,
          regression: false,
        },
      ],
    });
    const context = setup({
      loadStart,
      runCancel,
      loadCompare,
      loadState: async () => ({ saved: [], past: [report("OLD", { label: "main" })] }),
    });
    const { user } = context;
    const dialog = await openLoad(context);
    const field = (name: string) => within(dialog).getByRole("spinbutton", { name });

    await user.selectOptions(within(dialog).getByLabelText("What to send"), "Health");
    await user.clear(field("Virtual users"));
    await user.type(field("Virtual users"), "25");
    await user.type(field("p99, at most (ms)"), "8");
    await user.type(within(dialog).getByLabelText("Measured version"), "feature");
    await user.click(within(dialog).getByRole("button", { name: "Start" }));
    const [collection, draft, label] = loadStart.mock.calls[0]!;
    expect([collection, label]).toEqual(["C1", "feature"]);
    expect(draft).toMatchObject({ vus: 25, durationSecs: 10, thresholds: { maxP99Ms: 8 } });
    expect((draft as { scenario: string }).scenario).not.toBe("collection");

    for (const at of [1000, 2000]) {
      send({
        event: "progress",
        batch: { elapsed: at, active: 25, total, failures: {}, sample: sample(at) },
      });
    }
    await within(dialog).findByText("Running: 25 active users");
    expect(within(dialog).getByRole("img", { name: "Latency" })).toBeTruthy();
    // Fermer n'arrête pas un test en cours : le bouton le fait.
    expect(within(dialog).getByRole("button", { name: "Close" })).toHaveProperty("disabled", true);
    await user.click(within(dialog).getByRole("button", { name: "Stop" }));
    expect(runCancel).toHaveBeenCalledWith("RUN");

    send({ event: "finished", report: report("NEW", { label: "feature" }) });
    await within(dialog).findByText("Error rate: 0.25% (limit 0%)");
    expect(within(dialog).getByText("HTTP 500 × 2")).toBeTruthy();
    expect(within(dialog).getByText("status 200 × 1")).toBeTruthy();

    await user.selectOptions(within(dialog).getByLabelText("Compare with"), "OLD");
    await within(dialog).findByText("One regression beyond 10%.");
    expect(loadCompare).toHaveBeenCalledWith("C1", "OLD", "NEW", 0.1);
    expect(within(dialog).getByText(/\+50% \(regression\)/)).toBeTruthy();
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("enregistre, exporte et supprime un test", async () => {
    const draft = {
      format: 1,
      id: "L1",
      name: "Peak",
      scenario: "collection",
      vus: 5,
      environment: "staging",
      stages: [{ durationSecs: 30, target: 50 }],
    };
    let state: LoadState = {
      saved: [{ path: "loads/peak.load.yaml", draft }],
      past: [report("OLD")],
    };
    const loadSave = vi.fn<Transport["loadSave"]>().mockResolvedValue("loads/peak.load.yaml");
    const loadDelete = vi.fn<Transport["loadDelete"]>().mockImplementation(async () => {
      state = { ...state, saved: [] };
    });
    const saveText = vi.fn<Transport["saveText"]>().mockResolvedValue(true);
    const context = setup({
      loadState: async () => state,
      loadSave,
      loadDelete,
      saveText,
      loadK6: async () => "// k6",
      loadExport: async (_collection, id, format) => `${id}.${format}`,
    });
    const { user } = context;
    const dialog = await openLoad(context);
    await user.selectOptions(await within(dialog).findByLabelText("Test"), "Peak");
    await user.click(within(dialog).getByRole("button", { name: "Add a stage" }));
    await user.click(within(dialog).getByRole("button", { name: "Save the test" }));
    await within(dialog).findByText("Test saved: loads/peak.load.yaml");
    const [, path, sent] = loadSave.mock.calls[0]!;
    expect(path).toBe("loads/peak.load.yaml");
    expect(sent).toEqual({
      ...draft,
      stages: [
        { durationSecs: 30, target: 50 },
        { durationSecs: 10, target: 0 },
      ],
    });

    await user.click(within(dialog).getByRole("button", { name: "Export to k6…" }));
    await waitFor(() => expect(saveText).toHaveBeenLastCalledWith("load.js", "// k6"));
    await user.selectOptions(within(dialog).getByLabelText("Report"), "OLD");
    await user.click(within(dialog).getByRole("button", { name: "Export as HTML…" }));
    await waitFor(() => expect(saveText).toHaveBeenLastCalledWith("load.html", "OLD.html"));

    await user.click(within(dialog).getByRole("button", { name: "Delete the test" }));
    const confirm = await screen.findByRole("dialog", { name: "Delete the test" });
    await user.click(within(confirm).getByRole("button", { name: "Delete the test" }));
    await waitFor(() => expect(loadDelete).toHaveBeenCalledWith("C1", "loads/peak.load.yaml"));
  });

  it("montre pourquoi un test n'a pas pu se faire", async () => {
    const context = setup({
      loadStart: async (_collection, _draft, _label, onEvent) => {
        onEvent({
          event: "failed",
          error: { code: "load-scenario-empty", args: { scenario: "Users" } },
        });
        return "RUN";
      },
    });
    const dialog = await openLoad(context);
    await context.user.click(within(dialog).getByRole("button", { name: "Start" }));
    expect(await within(dialog).findByRole("alert")).toHaveProperty(
      "textContent",
      expect.stringContaining("nothing to send"),
    );
    expect(within(dialog).getByRole("button", { name: "Start" })).toHaveProperty("disabled", false);
  });
});

describe("formulaire et fichier", () => {
  it("garde les champs qu'il n'affiche pas et retire ceux qui sont vidés", () => {
    const known = {
      format: 1,
      id: "L1",
      name: "Peak",
      scenario: "S",
      vus: 2,
      threads: 3,
      rate: 50,
      iterations: 7,
      thresholds: { maxErrorRate: 0.07, minRps: 10, note: "x" },
      realtime: { message: "hi", ackTimeoutMs: 900 },
    };
    const form = toForm(known);
    expect(form).toMatchObject({ pace: "rate", length: "iterations", maxErrorRate: "7" });
    expect(toDraft(form, known)).toEqual(known);
    const { rate: _rate, ...rest } = known;
    expect(toDraft({ ...form, pace: "users", minRps: "", message: "" }, known)).toEqual({
      ...rest,
      thresholds: { maxErrorRate: 0.07, note: "x" },
      realtime: { ackTimeoutMs: 900 },
    });
    expect(toDraft(emptyForm("New"), undefined)).toEqual({
      format: 1,
      id: "",
      name: "New",
      scenario: "collection",
      vus: 10,
      durationSecs: 10,
    });
  });
});
