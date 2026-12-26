import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";

stubLayout();

async function openSettings(page: string, overrides?: Parameters<typeof setup>[0]) {
  const context = setup(overrides);
  await context.user.keyboard("{Control>},{/Control}");
  const nav = within(await screen.findByRole("navigation", { name: "Settings" }));
  await context.user.click(nav.getByRole("button", { name: page }));
  return context;
}

describe("listes des paramètres", () => {
  it("ajoute un hôte, montre l'erreur du cœur sous sa ligne, puis annule un retrait", async () => {
    const { user, settings, container } = await openSettings("Network and TLS");
    const area = within(screen.getByRole("region", { name: "Network and TLS" }));
    const add = (await area.findAllByRole("button", { name: "Add a host" }))[0]!;
    await user.click(add);
    await user.keyboard("https://x");
    await user.tab();
    await user.click(screen.getByRole("searchbox", { name: "Search settings" }));
    const table = area.getByRole("table", { name: "Hosts without proxy" });
    expect(await within(table).findByRole("alert")).toBeTruthy();
    expect(settings.user()).toEqual({});

    const host = within(table).getByRole("textbox", { name: "Host" });
    await user.clear(host);
    await user.type(host, "*.internal.test");
    await user.click(screen.getByRole("searchbox", { name: "Search settings" }));
    const saved = { proxy: { exclude: ["*.internal.test"] } };
    await waitFor(() => expect(settings.user()).toEqual(saved));
    expect(within(table).queryByRole("alert")).toBeNull();
    expect(await axeViolations(container)).toEqual([]);

    await user.click(within(table).getByRole("button", { name: "Remove row" }));
    await waitFor(() => expect(settings.user()).toEqual({ proxy: { exclude: [] } }));
    await user.click(area.getByRole("button", { name: "Undo removal" }));
    await user.click(screen.getByRole("searchbox", { name: "Search settings" }));
    await waitFor(() => expect(settings.user()).toEqual(saved));
  });

  it("garde une phrase de passe comme secret, et les champs inconnus de l'écran", async () => {
    const globalSet = vi.fn(async () => []);
    const { user, settings } = await openSettings("Network and TLS", { globalSet });
    settings.replace({ clientCertificates: [{ hosts: ["a.test"], pfx: "/c.pfx", extra: 1 }] });
    const table = await screen.findByRole("table", { name: "Client certificates" });
    await user.type(within(table).getByLabelText("Passphrase"), "s3cret");
    await user.click(screen.getByRole("searchbox", { name: "Search settings" }));
    await waitFor(() => expect(globalSet).toHaveBeenCalledOnce());
    const [name, value, secret] = globalSet.mock.calls[0] as unknown as [string, string, boolean];
    expect([value, secret]).toEqual(["s3cret", true]);
    await waitFor(() =>
      expect(settings.user()).toMatchObject({
        clientCertificates: [
          { hosts: ["a.test"], pfx: "/c.pfx", extra: 1, passphraseSecret: name },
        ],
      }),
    );
    expect(JSON.stringify(settings.user())).not.toContain("s3cret");
  });

  it("change un raccourci en pressant les touches et signale un conflit", async () => {
    const { user, settings, container } = await openSettings("Keyboard shortcuts");
    const change = screen.getByRole("button", { name: /^New tab: Ctrl\+T/ });
    await user.click(change);
    await user.keyboard("{Control>}k{/Control}");
    expect((await screen.findByRole("alert")).textContent).toContain("Command palette");
    expect(settings.user()).toEqual({});
    expect(await axeViolations(container)).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Use it here instead" }));
    await waitFor(() =>
      expect(settings.user()).toEqual({
        shortcuts: [
          { action: "tab.new", keys: "Ctrl+K" },
          { action: "palette.open", keys: "" },
        ],
      }),
    );
    await user.click(
      await screen.findByRole("button", { name: "Reset the shortcut of “Command palette”" }),
    );
    // Le raccourci d'origine est pris : l'écran le dit au lieu d'en faire deux.
    expect((await screen.findByRole("alert")).textContent).toContain("New tab");
  });
});

describe("champ de fichier ou de dossier", () => {
  it("montre le dossier en entier, propose de le créer, et garde les récents", async () => {
    let exists = false;
    const folderCreate = vi.fn(async () => {
      exists = true;
      return null;
    });
    const { user, settings } = await openSettings("General", {
      folderCreate,
      pathCheck: async (path) => ({
        resolved: path.replace("~", "/home/me"),
        exists: exists || !path.includes("new"),
        folder: true,
        readOnly: false,
        relative: null,
        secret: false,
        suggestions: [],
      }),
    });
    settings.replace({ general: { collections: { defaultFolder: "~/work" } } });
    const field = await screen.findByDisplayValue("/home/me/work");
    await user.clear(field);
    await user.type(field, "/new");
    await user.click(await screen.findByRole("button", { name: "Create it" }));
    expect(folderCreate).toHaveBeenCalledWith("/new");
    await waitFor(() => expect(screen.queryByText("This folder does not exist.")).toBeNull());
    await waitFor(() =>
      expect(settings.user()).toEqual({ general: { collections: { defaultFolder: "/new" } } }),
    );
    await user.click(screen.getByRole("button", { name: "Browse…" }));
    await waitFor(() =>
      expect(settings.user()).toEqual({
        general: { collections: { defaultFolder: "/picked/folder" } },
      }),
    );
    await user.click(screen.getByRole("button", { name: "Recent folders" }));
    expect(await screen.findByRole("menuitem", { name: "/picked/folder" })).toBeTruthy();
  });

  it("ne copie pas une clé déposée dans les paramètres", async () => {
    const fileAdoptContent = vi.fn();
    const { user } = await openSettings("Network and TLS", { fileAdoptContent });
    await user.click(screen.getByRole("button", { name: "Add a certificate" }));
    fireEvent.drop(screen.getByLabelText("Private key"), {
      dataTransfer: { getData: () => "", files: [new File(["x"], "id.key")], types: ["Files"] },
    });
    expect(await screen.findByText(/does not give the location of id.key/)).toBeTruthy();
    expect(fileAdoptContent).not.toHaveBeenCalled();
  });
});
