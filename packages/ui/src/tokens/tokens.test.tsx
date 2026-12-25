import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { OAuthTokenInfo } from "../bindings";
import { file, health, openRequest, setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";

stubLayout();

const token: OAuthTokenInfo = {
  key: "R1/abc",
  path: health.path,
  expiresAt: Date.now() + 3_600_000,
  scope: "read",
  renewable: true,
  claims: '{\n  "sub": "ada"\n}',
};
const oauth2 = (extra = {}) =>
  file("Health", {
    auth: { type: "oauth2", grant: "authorization_code", clientId: "app", ...extra },
  });

async function openAuth(context: ReturnType<typeof setup>) {
  await openRequest(context);
  const list = screen.getByRole("tablist", { name: "Request sections" });
  await context.user.click(within(list).getByRole("tab", { name: /Auth/ }));
  const type = await screen.findByRole<HTMLSelectElement>("combobox", {
    name: "Authentication type",
  });
  return { type, panel: within(type.closest<HTMLElement>('[role="tabpanel"]')!) };
}

describe("authentifications avancées", () => {
  it("chaque type a un formulaire accessible, entièrement traduit", async () => {
    const context = setup();
    const { type } = await openAuth(context);
    const types = [...type.options].map((option) => option.value);
    expect(types).toHaveLength(16);
    for (const name of types) {
      await context.user.selectOptions(type, name);
      const panel = type.closest<HTMLElement>('[role="tabpanel"]')!;
      // Une clé sans traduction s'affiche telle quelle.
      expect(panel.textContent, name).not.toMatch(/\b(auth|tokens)-[a-z]/i);
      expect(await axeViolations(panel), name).toEqual([]);
    }
  });

  it("OAuth 2 : les champs suivent le flux, un champ vidé reprend sa valeur par défaut", async () => {
    const context = setup();
    const { type, panel } = await openAuth(context);
    const { user } = context;
    await user.selectOptions(type, "oauth2");
    expect(panel.getByRole<HTMLInputElement>("checkbox", { name: "Use PKCE" }).checked).toBe(true);
    await user.type(
      panel.getByRole("textbox", { name: "Redirect URI (optional)" }),
      "x{Backspace}",
    );
    await user.selectOptions(panel.getByRole("combobox", { name: "Grant type" }), "password");
    expect(panel.queryByRole("textbox", { name: "Authorization URL" })).toBeNull();
    await user.type(panel.getByRole("textbox", { name: "Username" }), "ada");
    await user.keyboard("{Control>}s{/Control}");
    await waitFor(() =>
      expect(context.requests.files.get(health.path)).toMatchObject({
        auth: { type: "oauth2", grant: "password", pkce: true, username: "ada" },
      }),
    );
    expect(context.requests.files.get(health.path)).not.toHaveProperty("auth.redirectUri");
  });

  it("JWT : secret ou clé privée selon l'algorithme", async () => {
    const context = setup();
    const { type, panel } = await openAuth(context);
    await context.user.selectOptions(type, "jwt");
    expect(panel.getByLabelText("Secret")).toBeTruthy();
    await context.user.selectOptions(panel.getByRole("combobox", { name: "Algorithm" }), "ES256");
    expect(panel.queryByLabelText("Secret")).toBeNull();
    expect(panel.getByRole("textbox", { name: "Private key (PEM)" })).toBeTruthy();
  });
});

describe("jetons OAuth 2", () => {
  it("s'obtient au clavier par code d'appareil, puis s'oublie", async () => {
    let finish!: (value: OAuthTokenInfo) => void;
    const oauthTokenObtain = vi.fn<Transport["oauthTokenObtain"]>(
      (_collectionId, _path, _request, _page, onProgress) => {
        onProgress({ step: "device", userCode: "ABCD-EFGH", url: "https://id.test/device" });
        return new Promise((resolve) => (finish = resolve));
      },
    );
    const oauthTokenDelete = vi.fn<Transport["oauthTokenDelete"]>(async () => true);
    const context = setup({
      requestRead: async () => oauth2(),
      oauthTokenObtain,
      oauthTokenDelete,
    });
    const { panel } = await openAuth(context);
    const obtain = await panel.findByRole("button", { name: "Get a token" });
    obtain.focus();
    await context.user.keyboard("{Enter}");
    expect((await panel.findByRole("status")).textContent).toContain("ABCD-EFGH");
    expect(await axeViolations(context.container)).toEqual([]);
    finish(token);
    await panel.findByText(/^Valid until/);
    expect(panel.getByText(/"sub": "ada"/)).toBeTruthy();
    // Sans adresse de révocation, seul l'oubli local est proposé.
    expect(panel.queryByRole("button", { name: "Revoke" })).toBeNull();
    await context.user.click(panel.getByRole("button", { name: "Forget" }));
    await panel.findByText("No token yet.");
    expect(oauthTokenDelete).toHaveBeenCalledWith("C1", token.key);
  });

  it("une connexion annulée n'est pas une erreur ; un refus en est une", async () => {
    const oauthTokenObtain = vi
      .fn<Transport["oauthTokenObtain"]>()
      .mockRejectedValueOnce({ code: "oauth-cancelled", args: {} })
      .mockRejectedValueOnce({
        code: "auth-oauth2-refused",
        args: { reason: "invalid_client", message: "Unknown client" },
      });
    const context = setup({ requestRead: async () => oauth2(), oauthTokenObtain });
    const { panel } = await openAuth(context);
    const obtain = await panel.findByRole("button", { name: "Get a token" });
    await context.user.click(obtain);
    await waitFor(() => expect(oauthTokenObtain).toHaveBeenCalledTimes(1));
    expect(panel.queryByRole("alert")).toBeNull();
    await context.user.click(obtain);
    expect((await panel.findByRole("alert")).textContent).toContain("invalid_client");
  });

  it("changer d'onglet abandonne la connexion en attente", async () => {
    const oauthTokenCancel = vi.fn(async () => {});
    const context = setup({
      requestRead: async () => oauth2(),
      oauthTokenObtain: () => new Promise(() => {}),
      oauthTokenCancel,
    });
    const { panel } = await openAuth(context);
    await context.user.click(await panel.findByRole("button", { name: "Get a token" }));
    const list = screen.getByRole("tablist", { name: "Request sections" });
    await context.user.click(within(list).getByRole("tab", { name: /Body/ }));
    await waitFor(() => expect(oauthTokenCancel).toHaveBeenCalledOnce());
  });

  it("un jeton écrit dans la configuration ne se redemande pas", async () => {
    const context = setup({
      requestAuth: async (_collectionId, path) => ({
        config: { type: "oauth2", accessToken: "abc" },
        kind: "oauth2",
        source: { itemId: "R1", path },
      }),
    });
    const { panel } = await openAuth(context);
    await panel.findByText(/already contains its access token/);
    expect(panel.queryByRole("button", { name: "Get a token" })).toBeNull();
  });

  it("le gestionnaire liste, révoque et montre l'échec", async () => {
    const orphan = { ...token, key: "R9/x", path: null, expiresAt: 1, claims: null };
    let tokens = [token, orphan];
    const oauthTokenRevoke = vi
      .fn<Transport["oauthTokenRevoke"]>()
      .mockRejectedValueOnce({ code: "oauth-revoke-failed", args: { status: 503 } })
      .mockImplementation(async (_collectionId, key) => {
        tokens = tokens.filter((item) => item.key !== key);
        return null;
      });
    const { user } = setup({ oauthTokensList: async () => tokens, oauthTokenRevoke });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    await user.click(await screen.findByRole("button", { name: "OAuth 2 tokens" }));
    const dialog = within(await screen.findByRole("dialog"));
    expect(await dialog.findAllByRole("listitem")).toHaveLength(2);
    expect(dialog.getByText(/^Expired on/)).toBeTruthy();
    expect(await axeViolations(screen.getByRole("dialog"))).toEqual([]);
    // La configuration d'origine a disparu : rien à qui demander la révocation.
    const [revoke, ...others] = dialog.getAllByRole("button", { name: /^Revoke/ });
    expect(others).toHaveLength(0);
    await user.click(revoke!);
    expect((await dialog.findByRole("alert")).textContent).toContain("503");
    await user.click(revoke!);
    await waitFor(() => expect(dialog.getAllByRole("listitem")).toHaveLength(1));
  });
});
