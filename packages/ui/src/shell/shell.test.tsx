import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { FileStatus, GitOverview } from "../bindings";
import { countFiles, repositoryName } from "../git/GitBar";
import { openRequest, setup, stubLayout } from "../testApp";
import { createPanes } from "../uiState";

stubLayout();

describe("coque", () => {
  it("ferme plusieurs onglets par le clic droit", async () => {
    const context = setup();
    await openRequest(context);
    await context.user.click(screen.getByRole("button", { name: "New tab" }));
    const names = () => screen.getAllByRole("tab").map((tab) => tab.textContent);
    expect(names()).toHaveLength(4);
    const request = screen.getByRole("tab", { name: /Health/ });
    await context.user.pointer({ keys: "[MouseRight]", target: request });
    const menu = await screen.findByRole("menu");
    await context.user.click(
      within(menu).getByRole("menuitem", { name: "Close tabs to the left" }),
    );
    expect(names()).toHaveLength(2);
    await context.user.pointer({ keys: "[MouseRight]", target: request });
    await context.user.click(await screen.findByRole("menuitem", { name: "Close all tabs" }));
    expect(screen.queryAllByRole("tab")).toHaveLength(0);
  });

  it("déplace un onglet par glisser-déposer et par le clic droit", async () => {
    const uiStateSet = vi.fn(async () => null);
    const context = setup({ uiStateSet });
    await openRequest(context);
    const tab = (name: RegExp) => screen.getByRole("tab", { name });
    const strip = within(screen.getByRole("tablist", { name: "Open tabs" }));
    const names = () => strip.getAllByRole("tab").map((one) => one.textContent);
    expect(names().at(-1)).toContain("Health");
    const dataTransfer = { setData: () => {} };
    fireEvent.dragStart(tab(/Health/), { dataTransfer });
    fireEvent.dragOver(tab(/Start/), { dataTransfer });
    fireEvent.drop(tab(/Start/), { dataTransfer });
    expect(names()[0]).toContain("Health");
    await waitFor(() =>
      expect(uiStateSet).toHaveBeenLastCalledWith(
        "shell",
        expect.stringMatching(/"tabs":\[\{"key":"request:/),
      ),
    );
    await context.user.pointer({ keys: "[MouseRight]", target: tab(/Health/) });
    await context.user.click(await screen.findByRole("menuitem", { name: "Move right" }));
    expect(names()[1]).toContain("Health");
  });

  it("range les onglets cachés dans une liste, avec un filtre", async () => {
    const context = setup();
    await screen.findByRole("tab", { name: /Start/ });
    // La bande montre 200 px, chaque onglet en fait 100.
    const box = Element.prototype.getBoundingClientRect;
    Element.prototype.getBoundingClientRect = function () {
      const strip = this.closest('[role="tablist"]');
      if (!strip) return box.call(this);
      const at = [...strip.children].indexOf(this);
      return this === strip ? new DOMRect(0, 0, 200, 30) : new DOMRect(at * 100, 0, 100, 30);
    };
    try {
      for (let n = 0; n < 11; n++) await context.user.keyboard("{Control>}t{/Control}");
      fireEvent.scroll(screen.getByRole("tablist", { name: "Open tabs" }));
      await context.user.click(await screen.findByRole("button", { name: "Hidden tabs (10)" }));
      const list = await screen.findByRole("dialog", { name: "Hidden tabs (10)" });
      expect(within(list).getAllByRole("listitem")).toHaveLength(10);
      await context.user.type(within(list).getByRole("searchbox"), "zzz");
      expect(within(list).queryAllByRole("listitem")).toHaveLength(0);
      await context.user.clear(within(list).getByRole("searchbox"));
      await context.user.click(within(list).getAllByRole("button", { name: /^Close/ })[0]!);
      expect(screen.getAllByRole("tab", { hidden: true })).toHaveLength(11);
    } finally {
      Element.prototype.getBoundingClientRect = box;
    }
  });

  it("déplie le rail pour montrer les libellés, et s'en souvient", async () => {
    const uiStateSet = vi.fn(async () => null);
    const { user } = setup({ uiStateSet });
    await user.click(await screen.findByRole("button", { name: "Show labels" }));
    const rail = screen.getByRole("navigation", { name: "Sidebar" });
    expect(within(rail).getByText("Collections")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Hide labels" })).toBeTruthy();
    await waitFor(() =>
      expect(uiStateSet).toHaveBeenLastCalledWith("shell", expect.stringContaining('"rail":true')),
    );
  });

  it("ouvre l'aide du site", async () => {
    const openExternal = vi.fn(async () => null);
    const { user } = setup({ openExternal });
    await user.click(await screen.findByRole("button", { name: "Help" }));
    expect(openExternal).toHaveBeenCalledWith(
      "https://u-fetch.herilanto.com/docs/getting-started/",
    );
  });

  it("explique une fonction que la version web n'a pas", async () => {
    const context = setup({ missing: ["git", "plugins"] });
    await openRequest(context);
    expect(screen.queryByRole("contentinfo", { name: /Git status/ })).toBeNull();
    await context.user.click(screen.getByRole("button", { name: "Git" }));
    const dialog = await screen.findByRole("dialog", { name: "Git" });
    expect(within(dialog).getByRole("alert").textContent).toContain("not available");
    expect(within(dialog).getByRole("link").getAttribute("href")).toBe(
      "https://u-fetch.herilanto.com/downloads/",
    );
    await context.user.click(within(dialog).getByRole("button", { name: /Everything/ }));
    const all = await screen.findByRole("list", { name: "Limits of the web version" });
    expect(within(all).getByText("Plugins")).toBeTruthy();
    expect(within(all).queryByText("Load tests")).toBeNull();
  });
});

describe("barre git", () => {
  const overview: GitOverview = {
    branch: "main",
    upstream: "origin/main",
    ahead: 1,
    behind: 2,
    dirtyCount: 2,
  };
  const file = (index: string, worktree: string, conflict = false): FileStatus => ({
    path: `${index}${worktree}`,
    index,
    worktree,
    conflict,
  });

  it("montre le dépôt, la branche, les fichiers et les commits à échanger", async () => {
    let behind = 2;
    const gitPull = vi.fn(async () => {
      behind = 0;
      return overview;
    });
    const context = setup({
      gitOverview: async () => ({ ...overview, behind }),
      gitStatus: async () => [file("M", " "), file("?", "?")],
      gitRemotes: async () => [{ name: "origin", url: "git@forge.test:team/shop.git" }],
      gitPull,
    });
    await openRequest(context);
    const bar = await screen.findByRole("contentinfo", { name: "Git status of Shop" });
    for (const text of ["shop", "main", "1 staged", "1 changed", "1 to push"])
      expect(within(bar).getByText(text)).toBeTruthy();
    await context.user.click(within(bar).getByRole("button", { name: "2 to pull" }));
    expect(gitPull).toHaveBeenCalledOnce();
    await waitFor(() => expect(within(bar).queryByText(/to pull/)).toBeNull());
    await context.user.click(within(bar).getByTitle("Open git"));
    expect(await screen.findByRole("dialog", { name: "Git" })).toBeTruthy();
  });

  it("ne s'affiche pas hors d'un dépôt", async () => {
    const context = setup({
      gitOverview: () => Promise.reject({ code: "git-not-a-repository", args: {} }),
    });
    await openRequest(context);
    expect(screen.queryByRole("contentinfo", { name: /Git status/ })).toBeNull();
  });

  it("compte les fichiers et nomme le dépôt", () => {
    expect(
      countFiles([file("M", "M"), file("A", " "), file("?", "?"), file("U", "U", true)]),
    ).toEqual({ conflicts: 1, staged: 2, unstaged: 2 });
    expect(repositoryName("https://forge.test/team/shop.git")).toBe("shop");
    expect(repositoryName("C:\\Users\\me\\shop\\")).toBe("shop");
  });
});

it("garde la taille des zones et ignore un état illisible", () => {
  const save = vi.fn();
  const panes = createPanes(save);
  panes.load("{");
  panes.load('{"a":300,"b":"x"}');
  expect([panes.get("a"), panes.get("b")]).toEqual([300, undefined]);
  panes.set("a", 300);
  panes.set("a", 0);
  expect(save).not.toHaveBeenCalled();
  panes.set("a", 320);
  expect(save).toHaveBeenCalledWith('{"a":320}');
});
