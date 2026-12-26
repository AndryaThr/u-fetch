import { describe, expect, it } from "vitest";
import { createTabs } from "./tabs";

const keys = (tabs: ReturnType<typeof createTabs>) => tabs.tabs().map((t) => t.key);
const start = (key: string) => ({ key, kind: "start" as const });

describe("onglets", () => {
  it("ouvre, réactive un onglet existant, ferme vers le voisin de droite", () => {
    const tabs = createTabs();
    tabs.open(start("a"));
    tabs.open(start("b"));
    tabs.open(start("c"));
    tabs.open(start("a"));
    expect(keys(tabs)).toEqual(["a", "b", "c"]);
    expect(tabs.active()).toBe("a");
    tabs.close("a");
    expect(tabs.active()).toBe("b");
    tabs.close("c");
    expect(tabs.active()).toBe("b");
  });

  it("remplace l'aperçu par le suivant, sauf s'il est gardé", () => {
    const tabs = createTabs();
    tabs.open(start("a"));
    tabs.open(start("p1"), { preview: true });
    tabs.open(start("p2"), { preview: true });
    expect(keys(tabs)).toEqual(["a", "p2"]);
    tabs.keep("p2");
    tabs.open(start("p3"), { preview: true });
    expect(keys(tabs)).toEqual(["a", "p2", "p3"]);
    // Rouvrir normalement un aperçu le garde.
    tabs.open(start("p3"));
    expect(tabs.tabs().every((t) => !t.preview)).toBe(true);
  });

  it("place les épinglés en tête et les épargne dans « fermer les autres »", () => {
    const tabs = createTabs();
    for (const k of ["a", "b", "c", "d"]) tabs.open(start(k));
    tabs.togglePin("c");
    expect(keys(tabs)).toEqual(["c", "a", "b", "d"]);
    tabs.closeOthers("b");
    expect(keys(tabs)).toEqual(["c", "b"]);
    expect(tabs.active()).toBe("b");
    tabs.togglePin("c");
    expect(tabs.tabs()[0]).toMatchObject({ key: "c", pinned: false });
  });

  it("rouvre les onglets fermés à leur place, du plus récent au plus ancien", () => {
    const tabs = createTabs();
    for (const k of ["a", "b", "c"]) tabs.open(start(k));
    tabs.close("b");
    tabs.close("a");
    tabs.reopen();
    expect(keys(tabs)).toEqual(["a", "c"]);
    tabs.reopen();
    expect(keys(tabs)).toEqual(["a", "b", "c"]);
    expect(tabs.active()).toBe("b");
    tabs.reopen();
    expect(keys(tabs)).toEqual(["a", "b", "c"]);
  });

  it("déplace un onglet dans son groupe seulement", () => {
    const tabs = createTabs();
    for (const k of ["a", "b", "c", "d"]) tabs.open(start(k));
    tabs.togglePin("a");
    tabs.move("d", "b");
    expect(keys(tabs)).toEqual(["a", "d", "b", "c"]);
    tabs.move("d", "c");
    expect(keys(tabs)).toEqual(["a", "b", "c", "d"]);
    tabs.move("d", "a");
    tabs.shift("b", -1);
    tabs.shift("d", 1);
    expect(keys(tabs)).toEqual(["a", "b", "c", "d"]);
    tabs.shift("c", -1);
    expect(tabs.snapshot().tabs.map((t) => t.key)).toEqual(["a", "c", "b", "d"]);
  });

  it("parcourt les onglets en boucle", () => {
    const tabs = createTabs();
    for (const k of ["a", "b"]) tabs.open(start(k));
    tabs.cycle(1);
    expect(tabs.active()).toBe("a");
    tabs.cycle(-1);
    expect(tabs.active()).toBe("b");
  });

  it("restaure un état et retombe sur le premier onglet si l'actif a disparu", () => {
    const tabs = createTabs({
      tabs: [
        { key: "a", kind: "start", pinned: false, preview: false },
        { key: "b", kind: "settings", pinned: true, preview: false },
      ],
      active: "zzz",
    });
    expect(keys(tabs)).toEqual(["b", "a"]);
    expect(tabs.active()).toBe("a");
    expect(tabs.snapshot().tabs).toHaveLength(2);
  });
});
