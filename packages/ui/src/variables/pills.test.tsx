import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { Transport } from "../transport";
import { file, health, openRequest, setup, stubLayout } from "../testApp";
import { axeViolations, fakeVariables } from "../testing";
import { tokensOf } from "./lookup";

stubLayout();

const resolvePreview: Transport["resolvePreview"] = async (_collection, _path, template) => ({
  text: template,
  refs: tokensOf(template).map(({ name, start, end }) => ({
    name,
    start,
    end,
    value: name === "baseUrl" ? "https://example.test" : null,
    scope: name === "baseUrl" ? "global" : null,
    secret: false,
  })),
});

async function open(request: Record<string, unknown>) {
  const variables = fakeVariables({
    globals: [{ name: "baseUrl", value: "https://example.test", secret: false }],
  });
  const spy = vi.fn(resolvePreview);
  const context = setup({
    ...variables.transport,
    requestRead: async () => file("Health", request),
    resolvePreview: spy,
  });
  await openRequest(context);
  return { ...context, spy };
}
const pills = (field: HTMLElement) => [
  ...field.parentElement!.querySelectorAll<HTMLElement>(".uf-pill"),
];

describe("pastilles de variables", () => {
  it("montre les noms au repos, le texte exact au focus, et complète après {{", async () => {
    const { user, requests, container } = await open({ url: "{{baseUrl}}/{{absent}}" });
    const url = screen.getByRole<HTMLInputElement>("textbox", { name: "URL" });
    await waitFor(() =>
      expect(pills(url).map((pill) => [pill.textContent, pill.dataset.state])).toEqual([
        ["baseUrl", "defined"],
        ["absent", "undefined"],
      ]),
    );
    expect(url.value).toBe("{{baseUrl}}/{{absent}}");
    expect(url.getAttribute("aria-description")).toContain("absent (not defined)");
    expect(await axeViolations(container)).toEqual([]);

    await user.click(url);
    expect(pills(url)).toHaveLength(0);
    await user.type(url, "/{{{{ba");
    expect(await screen.findByRole("option", { name: "baseUrl" })).toBeTruthy();
    await user.keyboard("{Enter}");
    expect(url.value).toBe("{{baseUrl}}/{{absent}}/{{baseUrl}}");
    expect(url.selectionStart).toBe(url.value.length);
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        url: "{{baseUrl}}/{{absent}}/{{baseUrl}}",
      }),
    );
  });

  it("explique une variable au survol et ouvre l'écran pour la définir", async () => {
    const { user } = await open({ url: "{{absent}}" });
    const url = screen.getByRole("textbox", { name: "URL" });
    await waitFor(() => expect(pills(url)[0]?.dataset.state).toBe("undefined"));
    await user.hover(pills(url)[0]!);
    await user.click(await screen.findByRole("button", { name: "Define this variable" }));
    const dialog = await screen.findByRole("dialog");
    await waitFor(() => expect(within(dialog).getByDisplayValue("absent")).toBeTruthy());
  });

  it("deux cents en-têtes : peu d'appels au cœur, texte inchangé", async () => {
    const headers = Array.from({ length: 200 }, (_, i) => ({
      name: `X-${i}`,
      value: `{{v${i}}}`,
    }));
    const { user, spy } = await open({ url: "https://a.test", headers });
    await user.click(screen.getByRole("tab", { name: /Headers/ }));
    const table = screen.getByRole("table", { name: "Headers" });
    await waitFor(() =>
      expect(table.querySelectorAll('.uf-pill[data-state="undefined"]')).toHaveLength(200),
    );
    expect(spy.mock.calls.length).toBeLessThan(6);
    expect(within(table).getByDisplayValue("{{v199}}")).toBeTruthy();
  });

  it("coller plusieurs lignes les crée toutes ; la description reste cachée sans texte", async () => {
    const { user, requests } = await open({ url: "https://a.test" });
    await user.click(screen.getByRole("tab", { name: /Headers/ }));
    expect(screen.queryByRole("table")).toBeNull();
    await user.click(screen.getByRole("button", { name: "Add a header" }));
    fireEvent.paste(document.activeElement!, {
      clipboardData: { getData: () => "Accept: text/plain\nX-A: 1\n# X-B: 2" },
    });
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        headers: [
          { name: "Accept", value: "text/plain", enabled: true },
          { name: "X-A", value: "1", enabled: true },
          { name: "X-B", value: "2", enabled: false },
        ],
      }),
    );
    expect(screen.queryByRole("columnheader", { name: "Description" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "Descriptions" }));
    expect(screen.getByRole("columnheader", { name: "Description" })).toBeTruthy();
  });
});
