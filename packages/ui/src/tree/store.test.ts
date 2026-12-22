import { describe, expect, it } from "vitest";
import { entry } from "../testing";
import { visibleRows } from "./store";

// L'arbre (`Tree`) est réécrit à l'étape 5 du plan 77 ; sa suite revient avec
// lui. Le calcul des lignes visibles ne dépend d'aucun framework.

const users = entry("folder", "Users");
const getUser = entry("request", "Get user", users.path, { method: "POST" });
const health = entry("request", "Health");

describe("lignes visibles", () => {
  it("masque les enfants des dossiers repliés et donne niveaux et positions", () => {
    expect(visibleRows([users, getUser, health], new Set()).map((r) => r.entry.name)).toEqual([
      "Users",
      "Health",
    ]);
    const rows = visibleRows([users, getUser, health], new Set([users.path]));
    expect(rows.map((r) => [r.entry.name, r.depth, r.position, r.siblings, r.hasChildren])).toEqual(
      [
        ["Users", 0, 1, 2, true],
        ["Get user", 1, 1, 1, false],
        ["Health", 0, 2, 2, false],
      ],
    );
  });
});
