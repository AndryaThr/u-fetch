import { beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_UI_STATE, loadUiState, persistUiState } from "./uiState";

beforeEach(() => localStorage.clear());

describe("état de la coque", () => {
  it("relit ce qui a été enregistré", () => {
    const state = structuredClone(DEFAULT_UI_STATE);
    state.sidebar = { visible: false, width: 300 };
    state.density = "comfortable";
    persistUiState(state);
    expect(loadUiState()).toEqual(state);
  });

  it("ignore un état illisible ou des champs invalides", () => {
    localStorage.setItem("uf-ui-state", "{pas du json");
    expect(loadUiState()).toEqual(DEFAULT_UI_STATE);
    localStorage.setItem(
      "uf-ui-state",
      JSON.stringify({
        tabs: { tabs: [{ key: "x", kind: "inconnu", pinned: false, preview: false }, null] },
        sidebar: { visible: "oui", width: "large" },
        density: "énorme",
      }),
    );
    const state = loadUiState();
    expect(state.tabs.tabs).toEqual([]);
    expect(state.sidebar).toEqual(DEFAULT_UI_STATE.sidebar);
    expect(state.density).toBe("compact");
  });
});
