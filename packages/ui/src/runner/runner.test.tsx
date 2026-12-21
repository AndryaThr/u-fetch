import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { IndexEntry, ItemResult, RunEvent, RunRequest } from "../bindings";
import {
  axeViolations,
  collectionInfo,
  fakeCollections,
  fakeTransport,
  fakeTrees,
} from "../testing";

afterEach(cleanup);

const entries: IndexEntry[] = [
  {
    id: "R1",
    path: "collection/one.req.yaml",
    kind: "request",
    name: "One",
    method: "GET",
    url: "https://example.test/1",
    parent: null,
    order: "a",
  },
  {
    id: "R2",
    path: "collection/two.req.yaml",
    kind: "request",
    name: "Two",
    method: "GET",
    url: "https://example.test/2",
    parent: null,
    order: "b",
  },
];

const result = (name: string, id: string, passed: boolean): ItemResult => ({
  iteration: 0,
  index: 0,
  id,
  name,
  skipped: false,
  tests: [{ name: "statut", passed, skipped: false, error: passed ? null : "boom" }],
  error: null,
});

/** Ouvre la collection puis l'écran du runner. */
async function openRunner(transport: ReturnType<typeof fakeTransport>) {
  render(() => <App transport={transport} />);
  fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
  fireEvent.click(await screen.findByRole("button", { name: "Run collection" }));
  return await screen.findByRole("dialog", { name: "Run collection" });
}

describe("collection runner (plan 30)", () => {
  it("envoie le plan choisi, affiche les résultats et filtre les échecs", async () => {
    const plans: RunRequest[] = [];
    let emit: (event: RunEvent) => void = () => {};
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: entries });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      runStart: async (_collectionId, request, onEvent) => {
        plans.push(request);
        emit = onEvent;
        return "RUN1";
      },
    });
    const dialog = await openRunner(transport);

    // Ordre : « Two » remonté avant « One », puis les deux sélectionnées.
    fireEvent.click(within(dialog).getByRole("button", { name: "Move up Two" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Select all" }));
    const iterations = within(dialog).getByLabelText("Iterations");
    fireEvent.input(iterations, { target: { value: "2" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Start the run" }));

    await waitFor(() => expect(plans).toHaveLength(1));
    expect(plans[0]).toMatchObject({
      items: ["collection/two.req.yaml", "collection/one.req.yaml"],
      iterations: 2,
      bail: false,
      persistVariables: false,
      data: null,
    });

    emit({ event: "itemDone", iteration: 0, index: 0, result: result("Two", "T", true) });
    emit({ event: "itemDone", iteration: 0, index: 1, result: result("One", "O", false) });
    emit({
      event: "finished",
      iterations: 1,
      requests: 2,
      passed: 1,
      failed: 1,
      skipped: 0,
      tests: 2,
      failedTests: 1,
      stopped: false,
    });

    const table = await within(dialog).findByRole("table");
    expect(within(table).getByText("Two")).toBeTruthy();
    expect(within(table).getByText("One")).toBeTruthy();
    expect(
      within(dialog).getByText(
        "2 requests, 1 passed, 1 failed, 0 skipped, 1 failing tests out of 2.",
      ),
    ).toBeTruthy();

    fireEvent.click(within(dialog).getByLabelText("Failures only"));
    await waitFor(() => expect(within(table).queryByText("Two")).toBeNull());
    expect(within(table).getByText("One")).toBeTruthy();
    expect(await axeViolations(dialog)).toEqual([]);
  });

  it("relance les échecs et arrête l'exécution en cours", async () => {
    const plans: RunRequest[] = [];
    const cancelled: string[] = [];
    let emit: (event: RunEvent) => void = () => {};
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: entries });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      runStart: async (_collectionId, request, onEvent) => {
        plans.push(request);
        emit = onEvent;
        return "RUN1";
      },
      runCancel: async (runId: string) => {
        cancelled.push(runId);
      },
    });
    const dialog = await openRunner(transport);
    fireEvent.click(within(dialog).getByRole("button", { name: "Select all" }));
    fireEvent.click(within(dialog).getByRole("button", { name: "Start the run" }));
    await waitFor(() => expect(plans).toHaveLength(1));

    // Pendant l'exécution, le bouton d'arrêt remplace le lancement.
    fireEvent.click(await within(dialog).findByRole("button", { name: "Stop" }));
    await waitFor(() => expect(cancelled).toEqual(["RUN1"]));

    emit({
      event: "itemDone",
      iteration: 0,
      index: 0,
      result: result("One", "collection/one.req.yaml", false),
    });
    emit({
      event: "finished",
      iterations: 1,
      requests: 1,
      passed: 0,
      failed: 1,
      skipped: 0,
      tests: 1,
      failedTests: 1,
      stopped: true,
    });
    expect(await within(dialog).findByText("The run was stopped before the end.")).toBeTruthy();

    fireEvent.click(within(dialog).getByRole("button", { name: "Re-run failures" }));
    await waitFor(() => expect(plans).toHaveLength(2));
    expect(plans[1]!.items).toEqual(["collection/one.req.yaml"]);
  });
});
