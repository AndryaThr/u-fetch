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
      expect(
        within(editor).getByRole("img", { name: "variable absent, not defined" }).textContent,
      ).toBe("absent"),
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
    const scriptConvert = vi
      .fn<Transport["scriptConvert"]>()
      .mockResolvedValue({ code: "pm.new", notes: [{ expression: "bru.cwd()", line: 2 }] });
    const context = setup({ scriptLint, scriptConvert });
    const { user, requests, container } = context;
    await openRequest(context);
    await user.click(screen.getByRole("tab", { name: "Scripts" }));
    const panel = screen.getByRole("tabpanel", { name: "Scripts" });
    const view = viewOf(await within(panel).findByRole("textbox", { name: "Pre-request" }));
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

    // Un script illisible n'est pas touché ; sinon le code et le dialecte changent.
    scriptConvert.mockResolvedValueOnce({ code: "pm.env", notes: [{ expression: "", line: 1 }] });
    const button = within(panel).getByRole("button", { name: "Convert to pm" });
    await user.click(button);
    expect(await within(panel).findByText(/syntax error/)).toBeTruthy();
    expect(within(panel).getByRole<HTMLSelectElement>("combobox").value).toBe("bru");
    await user.click(button);
    expect(await within(panel).findByText(/bru\.cwd/)).toBeTruthy();
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        scripts: { preRequest: "pm.new", dialect: "pm" },
      }),
    );
    expect(scriptConvert).toHaveBeenCalledWith("pm.env", "bru", "pm");
    expect(await axeViolations(container)).toEqual([]);
  });
});
