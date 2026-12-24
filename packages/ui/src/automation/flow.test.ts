import { describe, expect, it } from "vitest";
import { layoutFlow } from "./flow";
import type { StepDraft } from "./model";

describe("disposition du graphe", () => {
  it("dispose étapes, groupes, boucles, branches et parallèles", () => {
    const steps: StepDraft[] = [
      { id: "start", request: "R" },
      { id: "boucle", loop: { times: 2 }, request: "R" },
      { id: "groupe", group: { steps: [{ id: "dedans", request: "R" }] } },
      {
        id: "choix",
        branch: [
          { when: "{{ true }}", steps: [{ id: "oui", request: "R" }] },
          { else: true, steps: [{ id: "non", request: "R" }] },
        ],
      },
      {
        id: "deux",
        parallel: [{ steps: [{ id: "a", request: "R" }] }, { steps: [{ id: "b", request: "R" }] }],
      },
    ];
    const layout = layoutFlow(steps);
    const byKey = new Map(layout.nodes.map((node) => [node.key, node]));
    expect(byKey.get("boucle")?.kind).toBe("loop");
    expect(byKey.get("groupe")?.kind).toBe("group");
    expect(byKey.get("choix")?.kind).toBe("branch");
    expect(byKey.get("deux")?.kind).toBe("parallel");
    expect(byKey.get("groupe")!.x).toBeLessThan(byKey.get("dedans")!.x);
    // Les branches d'un parallèle sont côte à côte.
    const a = byKey.get("deux#parallel0")!;
    const b = byKey.get("deux#parallel1")!;
    expect(a.y).toBe(b.y);
    expect(a.x).toBeLessThan(b.x);
    // Les chaînes relient l'étape suivante.
    expect(layout.edges).toContainEqual({ from: "start", to: "boucle" });
    expect(layout.edges).toContainEqual({ from: "choix", to: "choix#branch0" });
    // Des clés uniques, et tout le graphe tient dans son cadre.
    expect(new Set(layout.nodes.map((n) => n.key)).size).toBe(layout.nodes.length);
    for (const node of layout.nodes) {
      expect(node.x + node.width).toBeLessThanOrEqual(layout.width);
      expect(node.y + node.height).toBeLessThanOrEqual(layout.height);
    }
  });

  it("ne produit rien pour une automatisation sans étape", () => {
    expect(layoutFlow([])).toEqual({ nodes: [], edges: [], width: 190, height: 0 });
  });
});
