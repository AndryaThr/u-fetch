import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { axeViolations, fakeVariables } from "./testing";
import { health, openRequest, setup, stubLayout } from "./testApp";
import type { Transport } from "./transport";
import { UI_STATE_KEY } from "./uiState";

stubLayout();

describe("coque en cartes", () => {
  it("s'affiche sans violation d'accessibilité et signale ui_ready", async () => {
    const uiReady = vi.fn(async () => {});
    const { container } = setup({ uiReady });
    await screen.findByRole("heading", { name: "Collections", level: 1 });
    await waitFor(() => expect(uiReady).toHaveBeenCalledOnce());
    expect(await axeViolations(container)).toEqual([]);
  });

  it("replie la carte latérale et enregistre la disposition", async () => {
    const { user, collections } = setup();
    const separator = await screen.findByRole("separator", { name: "Resize sidebar" });
    await user.keyboard("{Control>}b{/Control}");
    expect(separator.isConnected).toBe(false);
    await waitFor(() =>
      expect(JSON.parse(collections.ui.get(UI_STATE_KEY)!)).toMatchObject({
        sidebar: { visible: false },
      }),
    );
  });

  it("ouvre la palette au clavier et lance une action", async () => {
    const { user } = setup();
    await screen.findByRole("heading", { name: "Collections", level: 1 });
    await user.keyboard("{Control>}k{/Control}");
    await user.type(await screen.findByRole("combobox"), "settings{Enter}");
    expect(await screen.findByRole("heading", { name: "Settings", level: 1 })).toBeTruthy();
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("change de densité et de thème à chaud", async () => {
    const { user, settings } = setup();
    await user.click(await screen.findByRole("button", { name: "Switch density" }));
    await waitFor(() => expect(document.documentElement.dataset.density).toBe("compact"));
    const before = document.documentElement.dataset.mode;
    await user.click(screen.getByRole("button", { name: "Color mode" }));
    await waitFor(() => expect(document.documentElement.dataset.mode).not.toBe(before));
    expect(settings.user()).toMatchObject({ general: { density: "compact" } });
  });
});

describe("arbre", () => {
  it("se déplie, se filtre et supprime après confirmation", async () => {
    const context = setup();
    const { user, trees } = context;
    await openRequest(context);
    const tree = screen.getByRole("tree");
    expect(within(tree).queryByRole("treeitem", { name: /Get user/ })).toBeNull();
    await user.type(screen.getByRole("searchbox", { name: "Filter requests" }), "get");
    expect(within(tree).getByRole("treeitem", { name: /Get user/ })).toBeTruthy();
    expect(within(tree).queryByRole("treeitem", { name: /Health/ })).toBeNull();
    await user.clear(screen.getByRole("searchbox", { name: "Filter requests" }));
    tree.focus();
    await user.keyboard("{End}{Delete}");
    expect(trees.calls.some(([call]) => call === "delete")).toBe(false);
    await user.click(
      within(await screen.findByRole("dialog")).getByRole("button", { name: "Delete" }),
    );
    expect(trees.calls).toContainEqual(["delete", "C1", health.path]);
  });
});

describe("requête et réponse", () => {
  it("enregistre les modifications et synchronise l'URL et les paramètres", async () => {
    const context = setup();
    const { user, requests, container } = context;
    const url = await openRequest(context);
    await user.type(url, "?page=2");
    const table = screen.getByRole("table", { name: "Params" });
    expect(within(table).getByDisplayValue("page")).toBeTruthy();
    await user.type(within(table).getByDisplayValue("2"), "5");
    expect((url as HTMLInputElement).value).toBe("https://example.test/health?page=25");
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        url: "https://example.test/health?page=25",
      }),
    );
    expect(await axeViolations(container)).toEqual([]);
  });

  it("n'oublie pas la dernière frappe quand l'onglet se ferme", async () => {
    const context = setup();
    const url = await openRequest(context);
    await context.user.type(url, "z");
    await context.user.keyboard("{Control>}w{/Control}");
    await waitFor(() =>
      expect(context.requests.files.get(health.path)).toMatchObject({
        url: "https://example.test/healthz",
      }),
    );
  });

  it("réessaie après un échec d'enregistrement sans perdre le brouillon", async () => {
    const requestSave = vi
      .fn<Transport["requestSave"]>()
      .mockRejectedValueOnce({ code: "io", args: { path: "health", message: "busy" } })
      .mockResolvedValue(null);
    const context = setup({ requestSave });
    const url = await openRequest(context);
    await context.user.type(url, "z");
    await screen.findByRole("alert");
    await context.user.keyboard("{Control>}s{/Control}");
    await waitFor(() => expect(requestSave).toHaveBeenCalledTimes(2));
    expect(requestSave.mock.lastCall?.[2]).toMatchObject({ url: "https://example.test/healthz" });
  });

  it("envoie avec Ctrl+Entrée et affiche le statut", async () => {
    const context = setup();
    await context.user.click(await openRequest(context));
    await context.user.keyboard("{Control>}{Enter}{/Control}");
    const card = screen.getByRole("region", { name: "Response" });
    expect(await within(card).findByText("200 OK")).toBeTruthy();
  });

  it("demande confirmation avant d'envoyer vers un environnement protégé", async () => {
    const variables = fakeVariables({
      active: "E1",
      environments: [
        {
          id: "E1",
          name: "Prod",
          color: null,
          protected: true,
          active: true,
          path: "environments/prod.yaml",
          draft: {},
          variables: [],
        },
      ],
    });
    const context = setup(variables.transport);
    await openRequest(context);
    await screen.findByRole("option", { name: "Prod" });
    await context.user.click(screen.getByRole("button", { name: "Send" }));
    const dialog = await screen.findByRole("dialog");
    expect(context.requests.calls.some(([call]) => call === "send")).toBe(false);
    await context.user.click(within(dialog).getByRole("button", { name: "Send" }));
    expect(context.requests.calls).toContainEqual(["send", "C1"]);
  });
});

describe("authentification, réglages et variables", () => {
  const openTab = async (context: ReturnType<typeof setup>, name: string) => {
    await openRequest(context);
    await context.user.click(screen.getByRole("tab", { name }));
    return screen.getByRole("tabpanel", { name });
  };

  it("enregistre une authentification et garde l'utilisateur en changeant de type", async () => {
    const context = setup();
    const { user, requests, container } = context;
    const panel = await openTab(context, "Auth");
    const type = within(panel).getByRole("combobox", { name: "Authentication type" });
    await user.selectOptions(type, "basic");
    await user.type(within(panel).getByRole("textbox", { name: "Username" }), "ada");
    await user.selectOptions(type, "digest");
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        auth: { type: "digest", username: "ada" },
      }),
    );
    expect(await axeViolations(container)).toEqual([]);
  });

  it("retire un réglage vidé au lieu de l'écrire vide", async () => {
    const context = setup();
    const { user, requests } = context;
    const panel = await openTab(context, "Settings");
    const [follow] = within(panel).getAllByRole("combobox");
    await user.selectOptions(follow!, "false");
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        settings: { followRedirects: false },
      }),
    );
    await user.selectOptions(follow!, "");
    await waitFor(() => expect(requests.files.get(health.path)).not.toHaveProperty("settings"));
  });

  it("crée un environnement ; un secret va au trousseau et pas dans le fichier", async () => {
    const variables = fakeVariables();
    const context = setup(variables.transport);
    const { user } = context;
    await openRequest(context);
    await user.click(screen.getByRole("button", { name: "Manage variables" }));
    const dialog = await screen.findByRole("dialog");
    await user.click(await within(dialog).findByRole("button", { name: "New environment" }));
    // Une ligne sans nom, ignorée, ne doit pas décaler le secret de la suivante.
    await user.click(within(dialog).getByRole("button", { name: "Add variable" }));
    await user.click(within(dialog).getByRole("button", { name: "Add variable" }));
    await user.type(within(dialog).getAllByRole("textbox", { name: "Name" }).at(-1)!, "token");
    await user.click(within(dialog).getAllByRole("checkbox", { name: "Secret" }).at(-1)!);
    await user.type(within(dialog).getByLabelText("New secret value"), "s3cret");
    expect(await axeViolations(dialog)).toEqual([]);
    await user.click(within(dialog).getByRole("button", { name: "Save environment" }));
    await waitFor(() => expect([...variables.secrets.values()]).toEqual(["s3cret"]));
    expect(JSON.stringify(variables.state().environments)).not.toContain("s3cret");
    expect(variables.state().environments[0]?.draft).toMatchObject({
      variables: [{ name: "token", secret: true }],
    });
  });

  it("demande le secret manquant, l'enregistre et renvoie la requête", async () => {
    const variables = fakeVariables();
    const requestSend = vi
      .fn<Transport["requestSend"]>()
      .mockRejectedValueOnce({
        code: "secret-missing",
        args: { name: "token", environment: "Dev" },
      })
      .mockResolvedValue(7);
    const context = setup({ ...variables.transport, requestSend });
    await openRequest(context);
    await context.user.click(screen.getByRole("button", { name: "Send" }));
    const dialog = await screen.findByRole("dialog", { name: "Missing secret" });
    await context.user.type(within(dialog).getByLabelText("New secret value"), "abc{Enter}");
    await waitFor(() => expect(requestSend).toHaveBeenCalledTimes(2));
    expect([...variables.secrets.values()]).toEqual(["abc"]);
    expect(screen.queryByRole("dialog")).toBeNull();
  });
});

describe("onglets de requête", () => {
  it("garde la réponse quand on change d'onglet, l'oublie quand on le ferme", async () => {
    const context = setup();
    const { user } = context;
    await openRequest(context);
    await user.click(screen.getByRole("button", { name: "Send" }));
    await screen.findByText("200 OK");
    await user.click(screen.getByRole("tab", { name: /Shop/ }));
    expect(screen.queryByText("200 OK")).toBeNull();
    await user.click(screen.getByRole("tab", { name: /Health/ }));
    expect(await screen.findByText("200 OK")).toBeTruthy();
    await user.keyboard("{Control>}w{/Control}");
    await user.click(within(screen.getByRole("tree")).getByRole("treeitem", { name: /Health/ }));
    await screen.findByRole("textbox", { name: "URL" });
    expect(screen.queryByText("200 OK")).toBeNull();
  });

  it("montre dans l'arbre la requête de l'onglet actif, dossiers dépliés", async () => {
    const context = setup();
    await openRequest(context);
    await context.user.click(screen.getByRole("tab", { name: /Shop/ }));
    await context.user.click(
      within(screen.getByRole("main")).getByRole("button", { name: /Get user/ }),
    );
    const row = await within(screen.getByRole("tree")).findByRole("treeitem", { name: /Get user/ });
    expect(row.getAttribute("aria-selected")).toBe("true");
  });
});
