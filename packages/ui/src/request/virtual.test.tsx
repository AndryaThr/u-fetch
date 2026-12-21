import { cleanup, render, screen, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { linesUrl } from "./response";
import { VirtualViewer } from "./VirtualViewer";

afterEach(cleanup);

describe("visualiseur virtuel (plan 17)", () => {
  it("ne rend que les lignes visibles, lues par fenêtres", async () => {
    globalThis.ResizeObserver ??= class {
      observe() {}
      disconnect() {}
      unobserve() {}
    } as unknown as typeof ResizeObserver;
    const asked: [number, number][] = [];
    render(() => (
      <VirtualViewer
        execId={3}
        pretty
        lines={5_000_000}
        label="Pretty"
        load={async (start, count) => {
          asked.push([start, count]);
          return Array.from({ length: count }, (_, i) => `ligne ${start + i}`);
        }}
      />
    ));
    const region = screen.getByRole("region", { name: "Pretty" });
    await waitFor(() => expect(region.textContent).toContain("ligne 0"));
    expect(asked).toEqual([[0, 1024]]);
    // 5 M lignes, mais seulement une poignée de nœuds dans le DOM.
    expect(region.querySelectorAll(".uf-virtual-row").length).toBeLessThan(100);
    // Hauteur plafonnée : défilement mis à l'échelle.
    expect((region.firstElementChild as HTMLElement).style.height).toBe("8000000px");
  });

  it("construit l'URL des lignes", () => {
    expect(linesUrl(7, 1024, 256, true)).toMatch(/\/lines\/7\?start=1024&count=256&pretty=1$/);
  });
});
