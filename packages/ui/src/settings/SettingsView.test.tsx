import { act, fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import schema from "../../../../schemas/settings.schema.json?raw";
import { setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import { PAGES, pageOf } from "./pages";
import { fields } from "./settings";

stubLayout();

async function openSettings(overrides?: Parameters<typeof setup>[0]) {
  const context = setup(overrides);
  await context.user.keyboard("{Control>},{/Control}");
  const nav = within(await screen.findByRole("navigation", { name: "Settings" }));
  const go = (name: string) => context.user.click(nav.getByRole("button", { name }));
  return { ...context, go };
}

describe("écran des paramètres", () => {
  it("range chaque paramètre dans une page, et aucune page n'est vide", () => {
    const used = new Set(fields(schema).map((field) => pageOf(field.path)));
    expect([...used].sort()).toEqual(PAGES.map((page) => page.id).sort());
    expect(pageOf("general.style")).toBe("appearance");
    expect(pageOf("requestDefaults.verifyTls")).toBe("network");
    expect(pageOf("requestDefaults.userAgent")).toBe("requests");
  });

  it("choisit un schéma, un style, les bordures et l'accent, aperçu à l'appui", async () => {
    const { user, settings } = await openSettings();
    act(() => settings.replace({ general: { borders: true } }));
    expect(await screen.findByRole("group", { name: "Preview" })).toBeTruthy();
    const schemes = await screen.findByRole("radiogroup", { name: "Color scheme" });
    await user.click(within(schemes).getByRole("radio", { name: /nord/i }));
    await user.click(screen.getByRole("radio", { name: "Cards" }));
    await user.click(screen.getByRole("switch", { name: "Borders between areas" }));
    await user.click(screen.getByRole("button", { name: "Pick the accent color" }));
    await user.click(await screen.findByRole("button", { name: "#16a34a" }));
    await waitFor(() =>
      expect(settings.user()).toEqual({
        general: { colorScheme: "nord", style: "card", borders: false, accentColor: "#16a34a" },
      }),
    );
    expect(document.documentElement.dataset.style).toBe("card");
    expect(document.documentElement.dataset.borders).toBe("off");
  });

  it("règle l'arrondi et l'espace, puis revient au style", async () => {
    const { user, settings } = await openSettings();
    const slider = await screen.findByRole("slider", { name: "Rounded corners" });
    expect(slider.getAttribute("aria-valuetext")).toBe("Automatic (6 px)");
    fireEvent.change(slider, { target: { value: "12" } });
    fireEvent.pointerUp(slider);
    fireEvent.change(screen.getByRole("slider", { name: "Space between areas" }), {
      target: { value: "4" },
    });
    await waitFor(() => expect(settings.user()).toEqual({ general: { radius: 12, gap: 4 } }));
    expect(document.documentElement.style.getPropertyValue("--uf-gap")).toBe("4px");
    await user.click(screen.getAllByRole("button", { name: "Back to inherited value" })[0]!);
    await waitFor(() => expect(settings.user()).toEqual({ general: { gap: 4 } }));
    expect(slider.getAttribute("aria-valuetext")).toBe("Automatic (6 px)");
  });

  it("cherche dans toutes les pages", async () => {
    const { user, go } = await openSettings();
    await go("Git");
    expect(await screen.findByLabelText("Default branch")).toBeTruthy();
    expect(screen.queryByLabelText("User-Agent")).toBeNull();
    await user.type(screen.getByRole("searchbox", { name: "Search settings" }), "user-agent");
    expect(await screen.findByLabelText("User-Agent")).toBeTruthy();
    expect(screen.queryByLabelText("Default branch")).toBeNull();
  });

  it("explique les réglages d'une fonction absente", async () => {
    const { user, go } = await openSettings({ missing: ["git"] });
    await go("Git");
    expect(screen.queryByLabelText("Default branch")).toBeNull();
    await user.click(
      within(screen.getByRole("region", { name: "Git" })).getByRole("button", { name: "Git" }),
    );
    expect(await screen.findByRole("dialog", { name: "Git" })).toBeTruthy();
  });

  it("n'a pas de défaut d'accessibilité", async () => {
    const { go, container } = await openSettings();
    await screen.findByRole("radiogroup", { name: "Color scheme" });
    for (const page of ["Appearance", "Fonts", "Network and TLS"]) {
      await go(page);
      expect(await axeViolations(container), page).toEqual([]);
    }
  });
});
