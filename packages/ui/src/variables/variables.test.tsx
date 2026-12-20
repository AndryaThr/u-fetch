import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { EffectiveAuth, EnvironmentsState, TemplatePreview } from "../bindings";
import type { RequestDraft } from "../request/model";
import {
  collectionInfo,
  entry,
  fakeCollections,
  fakeRequests,
  fakeTransport,
  fakeTrees,
  fakeVariables,
} from "../testing";
import type { Transport } from "../transport";

afterEach(cleanup);

const PATH = "collection/users/get.req.yaml";

function requestDraft(extra: Partial<RequestDraft> = {}): RequestDraft {
  return {
    format: 1,
    id: "R1",
    name: "Get user",
    method: "GET",
    url: "{{baseUrl}}/users",
    auth: { type: "inherit" },
    ...extra,
  };
}

function envState(): EnvironmentsState {
  return {
    environments: [
      {
        id: "ENV1",
        name: "dev",
        color: "green",
        protected: false,
        active: true,
        path: "environments/dev.yaml",
        draft: {
          format: 1,
          id: "ENV1",
          name: "dev",
          variables: [
            { name: "baseUrl", value: "https://dev.example" },
            { name: "token", secret: true },
          ],
        },
        variables: [
          {
            name: "baseUrl",
            secret: false,
            enabled: true,
            initial: "https://dev.example",
            current: "https://dev.example",
            overridden: false,
            defined: true,
          },
          {
            name: "token",
            secret: true,
            enabled: true,
            initial: null,
            current: null,
            overridden: false,
            defined: false,
          },
        ],
      },
    ],
    active: "ENV1",
    defaultEnvironment: null,
    globals: [],
    collection: [],
  };
}

async function openRequest(
  options: {
    draft?: RequestDraft;
    envs?: EnvironmentsState;
    transport?: Partial<Transport>;
  } = {},
) {
  const item = entry("request", "Get user", null, { id: "R1", path: PATH });
  const trees = fakeTrees({ C1: [item] });
  const requests = fakeRequests({ [PATH]: options.draft ?? requestDraft() });
  const collections = fakeCollections([collectionInfo("C1", "Shop")]);
  const variables = fakeVariables(options.envs);
  const transport = fakeTransport({
    ...collections.transport,
    ...trees.transport,
    ...requests.transport,
    ...variables.transport,
    ...options.transport,
  });
  const view = render(() => <App transport={transport} />);
  fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
  const tree = await screen.findByRole("tree", { name: "Items of Shop" });
  fireEvent.focus(tree);
  fireEvent.keyDown(tree, { key: "Enter" });
  await screen.findByLabelText("URL");
  return { ...view, transport, variables, requests };
}

describe("environnements (plan 14)", () => {
  it("sélectionne l'environnement actif et affiche la provenance au survol", async () => {
    const preview: TemplatePreview = {
      text: "https://dev.example/users",
      refs: [
        {
          name: "baseUrl",
          start: 0,
          end: 11,
          value: "https://dev.example",
          scope: "environment",
          scopeName: "dev",
          secret: false,
        },
      ],
    };
    const { variables } = await openRequest({
      envs: envState(),
      transport: { resolvePreview: async () => preview },
    });
    const select = screen.getByLabelText("Environment") as HTMLSelectElement;
    expect(select.value).toBe("ENV1");
    const chip = await waitFor(() => {
      const found = document.querySelector(".uf-var-chip");
      expect(found).toBeTruthy();
      return found!;
    });
    expect(chip.getAttribute("title")).toBe("baseUrl ← env dev = https://dev.example");

    fireEvent.change(select, { target: { value: "" } });
    await waitFor(() => expect(variables.calls).toContainEqual(["activate", "C1", null]));
  });

  it("ouvre l'éditeur tabulaire des variables", async () => {
    await openRequest({ envs: envState() });
    fireEvent.click(screen.getByRole("button", { name: "Manage variables" }));
    const dialog = await screen.findByRole("dialog", { name: "Variables and environments" });
    expect(within(dialog).getByDisplayValue("baseUrl")).toBeTruthy();
    expect(within(dialog).getAllByDisplayValue("https://dev.example").length).toBeGreaterThan(0);
    expect(within(dialog).getAllByLabelText("Secret").length).toBeGreaterThan(0);
  });

  it("gère les destinataires des secrets d'équipe age", async () => {
    await openRequest({ envs: envState() });
    fireEvent.click(screen.getByRole("button", { name: "Manage variables" }));
    const dialog = await screen.findByRole("dialog", { name: "Variables and environments" });
    fireEvent.click(within(dialog).getByRole("button", { name: "Team secrets" }));
    expect(await within(dialog).findByText("age1test")).toBeTruthy();
    fireEvent.input(within(dialog).getByLabelText("Recipient name"), { target: { value: "Bob" } });
    fireEvent.input(within(dialog).getByLabelText("Public key (age1…)"), {
      target: { value: "age1bob" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add recipient" }));
    expect(await within(dialog).findByText("Bob")).toBeTruthy();
  });
});

describe("authentification (plan 16)", () => {
  it("affiche la provenance héritée et enregistre un Bearer", async () => {
    const auth: EffectiveAuth = {
      config: { type: "basic" },
      kind: "basic",
      source: { itemId: "USERS", path: "collection/users/_folder.yaml" },
    };
    const { requests } = await openRequest({
      draft: requestDraft(),
      envs: envState(),
      transport: { requestAuth: async () => auth },
    });
    fireEvent.click(screen.getByRole("tab", { name: "Auth" }));
    expect(await screen.findByText("Basic ← folder users")).toBeTruthy();
    const select = screen.getByLabelText("Authentication type") as HTMLSelectElement;
    expect(select.value).toBe("inherit");
    fireEvent.change(select, { target: { value: "bearer" } });
    const token = await screen.findByLabelText("Token");
    fireEvent.input(token, { target: { value: "test-token" } });
    await waitFor(
      () => {
        const saved = requests.files.get(PATH) as RequestDraft;
        expect(saved.auth).toMatchObject({ type: "bearer", token: "test-token" });
      },
      { timeout: 2000 },
    );
  });
});

describe("secret manquant (plan 15)", () => {
  it("demande la valeur, l'enregistre dans le trousseau et relance l'envoi", async () => {
    let sends = 0;
    const customSend = async (
      _collectionId: string,
      _path: string,
      _request: unknown,
      _onEvent: (event: unknown) => void,
    ) => {
      sends += 1;
      if (sends === 1) {
        throw { code: "secret-missing", args: { name: "token", environment: "dev" } };
      }
      return 42;
    };
    const { variables } = await openRequest({
      envs: envState(),
      transport: { requestSend: customSend as Transport["requestSend"] },
    });
    await waitFor(() =>
      expect((screen.getByLabelText("Environment") as HTMLSelectElement).value).toBe("ENV1"),
    );
    fireEvent.click(screen.getByRole("button", { name: /Send/ }));
    const dialog = await screen.findByRole("dialog", { name: "Missing secret" });
    fireEvent.input(within(dialog).getByLabelText("New secret value"), {
      target: { value: "s3cret" },
    });
    fireEvent.click(within(dialog).getByRole("button", { name: "Store the secret" }));
    await waitFor(() =>
      expect(variables.calls).toContainEqual(["secretSet", "C1", "ENV1", "token"]),
    );
    await waitFor(() => expect(sends).toBe(2));
  });
});
