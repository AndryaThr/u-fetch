import { getIndentUnit } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { act, fireEvent, screen, waitFor } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { ExecEvent } from "./bindings";
import type { Transport } from "./transport";
import { file, health, openRequest, setup, stubLayout } from "./testApp";
import { fakeRequests } from "./testing";

stubLayout();

const BODY = '{"b":[1,2]}';

/** Envoie la requête ouverte ; la réponse est `text`. */
async function answer(
  settings: Record<string, unknown>,
  type: string,
  text: string,
  extra: Partial<Transport> = {},
) {
  const bytes = new TextEncoder().encode(text);
  const requests = fakeRequests({ [health.path]: file("Health") });
  const context = setup({
    ...requests.transport,
    requestSend: (collectionId, path, request, save, onEvent) =>
      requests.transport.requestSend(collectionId, path, request, save, (event: ExecEvent) =>
        onEvent(
          "meta" in event
            ? {
                ...event,
                meta: {
                  ...event.meta,
                  url: "https://shop.test/",
                  size: bytes.length,
                  headers: [{ name: "Content-Type", value: type }],
                },
              }
            : event,
        ),
      ),
    readBody: async () => new Response(bytes),
    responseTable: async () => ({ columns: ["b"], rows: [["1"]], total: 1, offset: 0 }),
    ...extra,
  });
  await openRequest(context);
  act(() => context.settings.replace(settings));
  await context.user.click(screen.getByRole("button", { name: "Send" }));
  await screen.findByText("200 OK");
  return context;
}
const shown = async () => {
  const editor = await screen.findByRole("textbox", { name: "Response" });
  return EditorView.findFromDOM(editor)!.state.doc.toString();
};

describe("paramètres suivis par l'interface", () => {
  it("l'éditeur suit ses réglages, même changés pendant la saisie", async () => {
    const context = setup({
      requestRead: async () => file("Health", { body: { type: "json", content: "" } }),
    });
    await openRequest(context);
    await context.user.click(screen.getByRole("tab", { name: "Body" }));
    const element = await screen.findByRole("textbox", { name: "Body content" });
    const view = EditorView.findFromDOM(element)!;
    const closing = () => view.state.languageDataAt<{ brackets?: string[] }>("closeBrackets", 0)[0];
    expect([view.state.tabSize, getIndentUnit(view.state), view.lineWrapping]).toEqual([
      2,
      2,
      false,
    ]);
    expect(closing()?.brackets).not.toEqual([]);
    const paste = () => {
      view.dispatch({ changes: { from: 0, to: view.state.doc.length } });
      fireEvent.paste(element, { clipboardData: { getData: () => BODY } });
      return view.state.doc.toString();
    };
    expect(paste()).not.toContain("\n");

    act(() =>
      context.settings.replace({
        editor: {
          tabSize: 4,
          insertSpaces: true,
          wordWrap: true,
          closeBrackets: false,
          formatJsonOnPaste: true,
        },
      }),
    );
    await waitFor(() => expect(view.state.tabSize).toBe(4));
    expect(getIndentUnit(view.state)).toBe(4);
    expect(closing()?.brackets).toEqual([]);
    expect(element.classList.contains("cm-lineWrapping")).toBe(true);
    expect(paste()).toBe(JSON.stringify(JSON.parse(BODY), null, 4));
    act(() => context.settings.replace({ editor: { vimMode: true } }));
    await waitFor(() =>
      expect(
        view.dom.classList.contains("cm-fat-cursor") ||
          view.dom.querySelector(".cm-vimMode, .cm-fat-cursor, .cm-vimCursorLayer"),
      ).toBeTruthy(),
    );
  });

  it("la réponse s'ouvre dans la vue choisie, mise en forme ou non", async () => {
    await answer({ response: { defaultView: "raw" } }, "application/json", BODY);
    expect(screen.getByRole("tab", { name: "Raw" }).ariaSelected).toBe("true");
    expect(await shown()).toBe(BODY);
  });

  it("la vue par défaut peut être un tableau", async () => {
    await answer({ response: { defaultView: "table" } }, "application/json", BODY);
    await screen.findByRole("columnheader", { name: "b" });
  });

  it("sans mise en forme automatique, le JSON s'affiche comme reçu", async () => {
    await answer({ response: { autoFormat: false } }, "application/json", BODY);
    expect(await shown()).toBe(BODY);
  });

  it("le menu Format vaut pour cette réponse, puis par défaut si on le garde", async () => {
    const saved: [string, unknown][] = [];
    const formats: unknown[] = [];
    const { user } = await answer({}, "application/json", BODY, {
      settingsSet: async (_scope, key, value) => {
        saved.push([key, value]);
        return { value: {}, origin: {}, warnings: [] };
      },
      responseSave: async (_id, _name, format) => {
        formats.push(format);
        return true;
      },
    });
    const open = (name: string) => user.click(screen.getByRole("button", { name }));
    await open("Format");
    await user.click(await screen.findByRole("menuitemradio", { name: "4 spaces" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Wrap long lines" }));
    await user.click(screen.getByRole("menuitemcheckbox", { name: "Sort JSON keys" }));
    expect(saved).toEqual([]);
    await user.click(screen.getByRole("menuitem", { name: "Keep as default" }));
    expect(saved).toEqual([
      ["response.indent", "spaces-4"],
      ["response.sortKeys", true],
      ["response.wordWrap", true],
    ]);
    expect(await shown()).toBe(JSON.stringify(JSON.parse(BODY), null, 4));
    const editor = screen.getByRole("textbox", { name: "Response" });
    expect(editor.classList.contains("cm-lineWrapping")).toBe(true);
    await open("Copy or save");
    await user.click(await screen.findByRole("menuitem", { name: "Save as received…" }));
    await open("Copy or save");
    await user.click(await screen.findByRole("menuitem", { name: "Save formatted…" }));
    expect(formats).toEqual([null, { indent: "spaces-4", sortKeys: true }]);
    await open("Copy or save");
    await user.click(await screen.findByRole("menuitem", { name: "Copy as received" }));
    expect(await navigator.clipboard.readText()).toBe(BODY);
  });

  it("les scripts de l'aperçu HTML restent coupés, sauf dans une page isolée", async () => {
    const html = "<script>1</script>";
    const { user, settings } = await answer({}, "text/html", html);
    await user.click(screen.getByRole("tab", { name: "Preview" }));
    const frame = async () => (await screen.findByTitle("Preview")) as HTMLIFrameElement;
    expect((await frame()).getAttribute("sandbox")).toBe("");
    expect((await frame()).srcdoc).toContain(html);
    act(() => settings.replace({ response: { htmlPreviewScripts: true } }));
    await waitFor(async () => expect((await frame()).hasAttribute("srcdoc")).toBe(false));
  });

  it("les images et les styles d'une page se chargent sur demande", async () => {
    const html = '<link rel="stylesheet" href="a.css"><script>1</script>';
    const asked: boolean[] = [];
    const failure = { code: "page-address-local", args: { url: "http://10.0.0.1/x.png" } };
    const resource = { status: 200, size: 12, durationMs: 3, error: null };
    const { user, settings } = await answer({}, "text/html", html, {
      responsePage: async (_collection, _path, _request, _exec, url, type, wanted) => {
        asked.push(wanted);
        expect([new URL(url).protocol, type]).toEqual(["https:", "text/html"]);
        return wanted
          ? {
              html: "<style>COMPLET</style>",
              skipped: 2,
              resources: [
                { ...resource, url: "https://e.test/a.css", kind: "style" },
                {
                  ...resource,
                  url: "http://10.0.0.1/x.png",
                  kind: "image",
                  status: null,
                  error: failure,
                },
              ],
            }
          : null;
      },
    });
    await user.click(screen.getByRole("tab", { name: "Preview" }));
    const always = await screen.findByRole("button", { name: /^Always for / });
    expect(screen.getByText("Images and styles not loaded.")).toBeTruthy();
    // L'aperçu ne joint jamais rien lui-même.
    const frame = () => screen.getByTitle("Preview") as HTMLIFrameElement;
    expect(frame().srcdoc).toMatch(/default-src 'none'.*a\.css/);
    expect(screen.getByText(/scripts of this page are not run/)).toBeTruthy();
    expect(asked).toEqual([false]);

    await user.click(always);
    await waitFor(() => expect(frame().srcdoc).toContain("COMPLET"));
    expect(asked).toEqual([false, true]);
    expect(settings.user()).toEqual({ response: { previewSites: ["shop.test"] } });
    expect(
      screen.getByText(/1 resource loaded\. 1 not loaded: see the Inspection tab\. 2 left out/),
    ).toBeTruthy();

    await user.click(screen.getByRole("tab", { name: "Inspection" }));
    const list = await screen.findByRole("region", { name: "Requests of the preview" });
    expect(list.textContent).toContain("https://e.test/a.css");
    expect(list.textContent).toContain("a public page may not reach http://10.0.0.1/x.png");
  });

  it("démarre à vide si on le demande", async () => {
    const saved = {
      tabs: { tabs: [{ key: "settings", kind: "settings", pinned: false, preview: false }] },
    };
    const settings = { general: { startup: "empty" } };
    setup({
      uiStateGet: async () => JSON.stringify(saved),
      settingsGet: async () => ({ value: settings, origin: {}, warnings: [] }),
    });
    await screen.findByRole("tab", { name: /Start/ });
    expect(screen.queryByRole("tab", { name: /Settings/ })).toBeNull();
  });
});
