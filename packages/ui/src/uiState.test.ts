import { describe, expect, it } from "vitest";
import { DEFAULT_UI_STATE, parseUiState } from "./uiState";

describe("état de la coque", () => {
  it("relit ce qui a été enregistré", () => {
    const state = structuredClone(DEFAULT_UI_STATE);
    state.sidebar = { visible: false, width: 300 };
    state.requestSplit = { orientation: "horizontal", size: 512 };
    state.tabs.tabs.push({
      key: "collection:C1",
      kind: "collection",
      pinned: true,
      preview: false,
      title: "Shop",
    });
    expect(parseUiState(JSON.stringify(state))).toEqual(state);
    expect(parseUiState(null)).toEqual(DEFAULT_UI_STATE);
  });

  it("ignore un état illisible ou des champs invalides", () => {
    expect(parseUiState("{pas du json")).toEqual(DEFAULT_UI_STATE);
    const state = parseUiState(
      JSON.stringify({
        tabs: {
          tabs: [
            { key: "x", kind: "inconnu", pinned: false, preview: false },
            { key: "y", kind: "start", pinned: false, preview: false, title: 3 },
            null,
          ],
        },
        sidebar: { visible: "oui", width: "large" },
        requestSplit: { orientation: "diagonale", size: "grand" },
      }),
    );
    expect(state.tabs.tabs).toEqual([]);
    expect(state.sidebar).toEqual(DEFAULT_UI_STATE.sidebar);
    expect(state.requestSplit).toEqual(DEFAULT_UI_STATE.requestSplit);
  });
});
