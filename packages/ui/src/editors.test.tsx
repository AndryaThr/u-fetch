import { currentCompletions, startCompletion, acceptCompletion } from "@codemirror/autocomplete";
import { EditorView } from "@codemirror/view";
import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { file, health, openRequest, setup, stubLayout } from "./testApp";
import { axeViolations, fakeVariables } from "./testing";
import type { Transport } from "./transport";

stubLayout();

const viewOf = (element: HTMLElement) => EditorView.findFromDOM(element)!;
/** Ajoute à la fin du texte, comme une frappe, et place le curseur après. */
const type = (view: EditorView, insert: string) => {
  const from = view.state.doc.length;
  view.dispatch({ changes: { from, insert }, selection: { anchor: from + insert.length } });
};
const suggestions = async (view: EditorView) => {
  startCompletion(view);
  await waitFor(() => expect(currentCompletions(view.state)).not.toEqual([]));
  return currentCompletions(view.state).map((option) => option.label);
};

describe("aides à la saisie", () => {
  it("corps : colore les variables et complète leur nom", async () => {
    const variables = fakeVariables({
      globals: [{ name: "baseUrl", value: "https://example.test", secret: false }],
    });
    const context = setup({
      ...variables.transport,
      requestRead: async () => file("Health", { body: { type: "json", content: "{{absent}}" } }),
      resolvePreview: async (_collectionId, _path, template) => ({
        text: template,
        refs: template.startsWith("{{absent}}")
          ? [{ name: "absent", start: 0, end: 10, value: null, secret: false }]
          : [],
      }),
    });
    await openRequest(context);
    await context.user.click(screen.getByRole("tab", { name: "Body" }));
    const editor = await screen.findByRole("textbox", { name: "Body content" });
    await waitFor(() =>
      expect(editor.querySelector(".uf-var-undefined")?.textContent).toBe("{{absent}}"),
    );
    const view = viewOf(editor);
    type(view, " {{ba");
    expect(await suggestions(view)).toEqual(["baseUrl"]);
    // CodeMirror ignore une validation trop proche de l'ouverture de la liste.
    await waitFor(() => expect(acceptCompletion(view)).toBe(true));
    expect(view.state.doc.toString()).toBe("{{absent}} {{baseUrl}}");
    await waitFor(() =>
      expect(context.requests.files.get(health.path)).toMatchObject({
        body: { content: "{{absent}} {{baseUrl}}" },
      }),
    );
  });

  it("scripts : complète pm, signale une erreur de syntaxe et suit le dialecte", async () => {
    const scriptLint = vi
      .fn<Transport["scriptLint"]>()
      .mockResolvedValue([{ line: 1, message: "unexpected token" }]);
    const context = setup({ scriptLint });
    const { user, requests, container } = context;
    await openRequest(context);
    await user.click(screen.getByRole("tab", { name: "Scripts" }));
    const panel = screen.getByRole("tabpanel", { name: "Scripts" });
    const view = viewOf(within(panel).getByRole("textbox", { name: "Pre-request" }));
    type(view, "pm.env");
    expect(await suggestions(view)).toContain("pm.environment.get");
    await waitFor(() => expect(scriptLint).toHaveBeenCalledWith("pm.env", "pm"));
    await waitFor(() => expect(panel.querySelector(".cm-lint-marker-error")).toBeTruthy());

    await user.selectOptions(within(panel).getByRole("combobox"), "bru");
    await waitFor(() => expect(scriptLint).toHaveBeenCalledWith("pm.env", "bru"));
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        scripts: { preRequest: "pm.env", dialect: "bru" },
      }),
    );
    expect(await axeViolations(container)).toEqual([]);
  });
});
