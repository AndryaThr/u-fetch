import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { CoreError } from "./bindings";
import { errorFacts, hasDetails, maskSecrets } from "./errors";
import { setup, stubLayout } from "./testApp";

stubLayout();

describe("détails d'une erreur", () => {
  it("masque les secrets", () => {
    for (const [text, leaked] of [
      ["fatal: https://me:hunter22@forge.test/a.git", "hunter22"],
      ["Authorization: Bearer abcdef123456", "abcdef123456"],
      ['{"access_token":"s3cr3t","id":1}', "s3cr3t"],
      ["GET /?api_key=s3cr3t&page=2", "s3cr3t"],
      ["password = 's3 cr3t'", "cr3t"],
      ["eyJhbGciOi.eyJzdWIi.c2lnbmF0dXJl", "c2lnbmF0dXJl"],
    ] as const) {
      expect(maskSecrets(text)).not.toContain(leaked);
      expect(maskSecrets(text)).toContain("•••");
    }
    expect(maskSecrets("C:\\api\\x.yaml: line 3, page=2")).toBe("C:\\api\\x.yaml: line 3, page=2");
  });

  it("n'existent que si l'erreur dit plus que son message", () => {
    const error: CoreError = { code: "io", args: { path: "/a", message: "denied" } };
    expect(hasDetails(error, "Cannot access /a: denied")).toBe(false);
    expect(hasDetails(error, "Cannot access /a")).toBe(true);
    expect(errorFacts(error)).toEqual({
      code: "io",
      message: 'io path="/a" message="denied"',
      place: "/a",
      cause: "denied",
    });
  });
});

describe("bandeau d'erreur", () => {
  it("garde les erreurs de chaque action, se ferme et s'efface à la réussite", async () => {
    let broken = true;
    const writeText = vi.fn(async (_text: string) => {});
    const { user } = setup({
      openWindow: async () => {
        if (broken) throw { code: "window-open-failed", args: { reason: "no display" } };
        return null;
      },
      openExternal: () =>
        Promise.reject({ code: "collection-unknown", args: { id: "https://a:pw@h/" } }),
    });
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: { writeText } });
    await user.click(await screen.findByRole("button", { name: "Help" }));
    const banner = await screen.findByRole("alert");
    await user.click(within(banner).getByRole("button", { name: "Details" }));
    const dialog = await screen.findByRole("dialog", { name: "Error details" });
    await user.click(within(dialog).getByRole("button", { name: "Copy the details" }));
    expect(writeText.mock.lastCall![0]).toContain("Code: collection-unknown");
    expect(writeText.mock.lastCall![0]).not.toContain("pw");
    await user.click(within(dialog).getByRole("button", { name: "Close" }));

    await user.keyboard("{Control>}{Shift>}n{/Shift}{/Control}");
    await waitFor(() => expect(screen.getByRole("alert").textContent).toContain("no display"));
    expect(within(screen.getByRole("alert")).getByText("1 more")).toBeTruthy();
    broken = false;
    await user.keyboard("{Control>}{Shift>}n{/Shift}{/Control}");
    await waitFor(() => expect(screen.getByRole("alert").textContent).not.toContain("no display"));
    act(() => within(screen.getByRole("alert")).getByRole("button", { name: /Close/ }).focus());
    await user.keyboard("{Escape}");
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
