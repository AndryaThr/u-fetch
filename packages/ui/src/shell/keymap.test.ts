import { describe, expect, it } from "vitest";
import { actionOf, DEFAULT_KEYMAP, shortcutOf } from "./keymap";

const key = (key: string, init: KeyboardEventInit = {}) =>
  new KeyboardEvent("keydown", { key, ...init });

describe("raccourcis", () => {
  it("normalise les événements clavier", () => {
    expect(shortcutOf(key("k", { ctrlKey: true }))).toBe("Ctrl+K");
    expect(shortcutOf(key("T", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+Shift+T");
    expect(shortcutOf(key("+", { ctrlKey: true, shiftKey: true }))).toBe("Ctrl+=");
    expect(shortcutOf(key("Tab", { ctrlKey: true }))).toBe("Ctrl+Tab");
    expect(shortcutOf(key("k"))).toBeUndefined();
    expect(shortcutOf(key("Control", { ctrlKey: true }))).toBeUndefined();
  });

  it("trouve l'action associée", () => {
    expect(actionOf(key("k", { ctrlKey: true }))).toBe("palette.open");
    expect(actionOf(key("t", { ctrlKey: true, shiftKey: true }))).toBe("tab.reopen");
    expect(actionOf(key("q", { ctrlKey: true }))).toBeUndefined();
  });

  it("n'attribue jamais deux actions au même raccourci", () => {
    const bound = Object.values(DEFAULT_KEYMAP).filter(Boolean);
    expect(new Set(bound).size).toBe(bound.length);
  });
});
