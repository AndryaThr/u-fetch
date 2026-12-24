import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import type { PluginInfo } from "../bindings";
import { openRequest, setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";

stubLayout();

const plugin = (change: Partial<PluginInfo> = {}): PluginInfo => ({
  id: "signer",
  name: "Signature maison",
  version: "1.2.0",
  kind: "auth",
  permissions: ["network:api.test", "env:SIGN_KEY"],
  enabled: false,
  inCollection: false,
  provides: null,
  ...change,
});

async function openPlugins(overrides: Partial<Transport>) {
  const context = setup(overrides);
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "Plugins" }));
  return { ...context, dialog: await screen.findByRole("dialog", { name: "Plugins" }) };
}

it("montre les accès demandés et n'installe qu'après accord", async () => {
  const pluginInstall = vi.fn<Transport["pluginInstall"]>(async () => [plugin()]);
  const pluginEnable = vi.fn<Transport["pluginEnable"]>(async () => [plugin({ enabled: true })]);
  const { user, container } = await openPlugins({
    pluginPick: async () => ({
      id: "signer",
      name: "Signature maison",
      version: "1.2.0",
      kind: "auth",
      permissions: ["network:api.test", "env:SIGN_KEY"],
      replaces: "1.1.0",
    }),
    pluginInstall,
    pluginEnable,
  });
  await screen.findByText("No plugin installed");

  await user.click(screen.getByRole("button", { name: "Install an archive…" }));
  let consent = await screen.findByRole("dialog", { name: "Install “Signature maison”?" });
  within(consent).getByText("Network: api.test");
  within(consent).getByText("Read the environment variable SIGN_KEY");
  within(consent).getByText(/replaces version 1\.1\.0/);
  expect(await axeViolations(container.ownerDocument.body)).toEqual([]);
  await user.click(within(consent).getByRole("button", { name: "Cancel" }));
  expect(pluginInstall).not.toHaveBeenCalled();

  await user.click(await screen.findByRole("button", { name: "Install a folder…" }));
  consent = await screen.findByRole("dialog", { name: "Install “Signature maison”?" });
  await user.click(within(consent).getByRole("button", { name: "Grant and install" }));
  expect(pluginInstall.mock.calls[0]![1]).toEqual(["network:api.test", "env:SIGN_KEY"]);

  const row = await screen.findByRole("listitem", { name: "Signature maison" });
  const everywhere = within(row).getByRole<HTMLInputElement>("checkbox", {
    name: "Active in all collections",
  });
  expect(everywhere.checked).toBe(false);
  await user.click(everywhere);
  expect(pluginEnable.mock.calls[0]!.slice(1)).toEqual(["signer", true, true]);
  await waitFor(() =>
    expect(
      within(screen.getByRole("listitem", { name: "Signature maison" })).getByRole("checkbox", {
        name: "Active in all collections",
        checked: true,
      }),
    ).toBeTruthy(),
  );
});

it("dit comment appeler une fonction, et confirme avant de désinstaller", async () => {
  const pluginUninstall = vi.fn<Transport["pluginUninstall"]>(async () => []);
  const { user } = await openPlugins({
    pluginsList: async () => [
      plugin({
        kind: "template-fn",
        permissions: [],
        provides: { name: "upper", description: "Met en majuscules" },
      }),
    ],
    pluginUninstall,
  });
  await screen.findByText("{{fn:upper …}}");
  screen.getByText("No access to files, network or environment.");
  await user.click(screen.getByRole("button", { name: "Uninstall" }));
  expect(pluginUninstall).not.toHaveBeenCalled();
  const confirm = await screen.findByRole("dialog", { name: "Uninstall" });
  await user.click(within(confirm).getByRole("button", { name: "Uninstall" }));
  await screen.findByText("No plugin installed");
  expect(pluginUninstall.mock.calls[0]![1]).toBe("signer");
});

it("l'onglet Auth règle un plugin, et n'enregistre que des réglages lisibles", async () => {
  const requestAuth = vi.fn<Transport["requestAuth"]>(async () => ({
    kind: "none",
    source: null,
    config: null,
  }));
  const context = setup({ requestAuth, pluginsList: async () => [plugin()] });
  await openRequest(context);
  const { user } = context;
  const sent = () => (requestAuth.mock.calls.at(-1)?.[2] as { auth?: unknown } | undefined)?.auth;
  await user.click(await screen.findByRole("tab", { name: /Auth/ }));
  await user.selectOptions(
    await screen.findByRole("combobox", { name: "Authentication type" }),
    "plugin",
  );
  const choice = await screen.findByRole("combobox", { name: "Plugin" });
  await within(choice).findByRole("option", { name: "Signature maison" });
  await user.selectOptions(choice, "signer");
  // Installé mais pas actif ici : dit avant l'envoi.
  screen.getByText(/not active here/);

  const config = () => screen.getByRole("textbox", { name: /Plugin settings/ });
  fireEvent.change(config(), { target: { value: '{"key": "{{token}}"}' } });
  const saved = { type: "plugin", plugin: "signer", config: { key: "{{token}}" } };
  await waitFor(() => expect(sent()).toEqual(saved));
  fireEvent.change(config(), { target: { value: '{"key": ' } });
  await screen.findByText(/A JSON object is expected/);
  await new Promise((resolve) => setTimeout(resolve, 300));
  expect(sent()).toEqual(saved);
});
