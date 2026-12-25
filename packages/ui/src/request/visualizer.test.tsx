import { render } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import Handlebars from "handlebars";
import type { Visualizer } from "../bindings";
import { AppContext, type AppServices } from "../context";
import { VisualizerView } from "./VisualizerView";
import { visualizerDocument } from "./visualizerDocument";

const visualizer: Visualizer = {
  template: "<p>{{name}} — {{#each items}}{{this}}{{/each}}</p>",
  data: { name: "Ada", items: [1, 2] },
};

describe("visualiseur (plan 59)", () => {
  it("le document de l'iframe est isolé et porte la CSP stricte", () => {
    const html = visualizerDocument(visualizer);
    expect(html).toContain("default-src 'none'");
    expect(html).toContain("script-src 'unsafe-inline'");
    expect(html).toContain("style-src 'unsafe-inline'");
    expect(html).toContain("img-src data:");
    expect(html).toContain("connect-src 'none'");
    expect(html).not.toContain("allow-same-origin");
    expect(html).toContain("Ada");
  });

  it("un gabarit ne peut pas sortir de son <script> ni emporter d'autres données", () => {
    const html = visualizerDocument({
      template: "</script><script>window.parent.__TAURI__.core.invoke('x')</script>",
      data: { only: "this-response" },
    });
    expect(html).not.toContain("</script><script>window.parent");
    expect(html).toContain("only");
    expect(html).not.toContain("another-response");
  });

  it("la page isolée reçoit le document, et elle seule", async () => {
    const services = { transport: { frame: "about:blank" } } as unknown as AppServices;
    const { container } = render(
      <AppContext.Provider value={services}>
        <VisualizerView visualizer={visualizer} title="Visualisation" />
      </AppContext.Provider>,
    );
    const page = container.querySelector("iframe")!.contentWindow!;
    const sent = vi.spyOn(page, "postMessage").mockImplementation(() => {});
    const ready = { source: "uf-frame", type: "ready" };
    window.dispatchEvent(new MessageEvent("message", { data: ready, source: window }));
    expect(sent).not.toHaveBeenCalled();
    window.dispatchEvent(new MessageEvent("message", { data: ready, source: page }));
    const [message] = sent.mock.calls[0] as unknown as [{ type: string; html: string }];
    expect(message.type).toBe("document");
    expect(message.html).toContain("Handlebars.compile");
  });

  it("le gabarit du corpus Postman se rend sans erreur avec Handlebars", () => {
    // Le corpus contient `pm.visualizer.set('<p>{{ a }}</p>', {})`.
    const template = Handlebars.compile("<p>{{a}}</p>");
    expect(template({ a: "Bonjour" })).toBe("<p>Bonjour</p>");
    expect(Handlebars.compile(visualizer.template)(visualizer.data)).toBe("<p>Ada — 12</p>");
  });

  it("les origines autorisées sont ajoutées à la CSP, les valeurs douteuses rejetées", () => {
    const html = visualizerDocument(visualizer, ["https://cdn.example", "javascript:alert(1)"]);
    expect(html).toContain("img-src data: https://cdn.example;");
    expect(html).not.toContain("javascript:");
  });

  it("le document s'exécute et le gabarit Handlebars s'affiche dans l'iframe", async () => {
    const { JSDOM } = await import("jsdom");
    const dom = new JSDOM(visualizerDocument(visualizer), { runScripts: "dangerously" });
    const root = dom.window.document.getElementById("uf-visualizer-root");
    expect(root?.textContent).toBe("Ada — 12");
    expect(root?.innerHTML).toContain("<p>");
  });
});
