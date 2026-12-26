import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import { setup, stubLayout } from "./testApp";

stubLayout();

type Context = ReturnType<typeof setup>;

/** Avance avec Tab jusqu'à l'élément voulu ; échoue s'il n'est pas atteignable. */
async function tabTo({ user }: Context, element: HTMLElement, backwards = false) {
  for (let i = 0; i < 80; i++) {
    if (element === document.activeElement) return;
    await user.tab({ shift: backwards });
  }
  throw new Error("élément hors de portée de la touche Tab");
}

/** De l'accueil à la requête `Health`, sans souris ; le focus reste dans l'arbre. */
async function openHealth(context: Context) {
  await tabTo(context, (await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
  await context.user.keyboard("{Enter}");
  const tree = await screen.findByRole("tree");
  await tabTo(context, tree, true);
  await context.user.keyboard("{End}{Enter}");
  await screen.findByRole("textbox", { name: "URL" });
  return tree;
}

describe("sans souris", () => {
  it("ouvre une collection, une requête, la modifie, l'envoie et ferme l'onglet", async () => {
    const requestSend = vi.fn(async () => 1);
    const context = setup({ requestSend });
    const { user } = context;
    const tree = await openHealth(context);
    expect(document.activeElement).toBe(tree);

    await tabTo(context, screen.getByRole("textbox", { name: "URL" }));
    await user.keyboard("x{Control>}{Enter}{/Control}");
    await waitFor(() => expect(requestSend).toHaveBeenCalledOnce());

    // Le champ disparaît avec son onglet : le focus va à l'onglet suivant.
    await user.keyboard("{Control>}w{/Control}");
    await waitFor(() => expect(document.activeElement?.getAttribute("role")).toBe("tab"));
    expect(document.activeElement?.getAttribute("aria-selected")).toBe("true");
  });

  it("menu de l'arbre : le focus revient à l'arbre, la sélection au voisin", async () => {
    const context = setup();
    const { user } = context;
    const tree = await openHealth(context);
    await user.keyboard("{Shift>}{F10}{/Shift}");
    await screen.findByRole("menu");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(document.activeElement).toBe(tree));

    await user.keyboard("{Shift>}{F10}{/Shift}");
    await screen.findByRole("menu");
    await user.keyboard("{End}{Enter}");
    const dialog = await screen.findByRole("dialog");
    await tabTo(context, within(dialog).getByRole("button", { name: "Delete" }));
    await user.keyboard("{Enter}");
    await waitFor(() => expect(document.activeElement).toBe(tree));
    await waitFor(() =>
      expect(within(tree).queryByRole("treeitem", { name: /Health/ })).toBeNull(),
    );
    expect(within(tree).getByRole("treeitem", { selected: true }).textContent).toContain("Users");
  });

  it("palette : Entrée attend la réponse à ce qui vient d'être tapé", async () => {
    let answer = () => {};
    const { user } = setup({
      paletteSearch: (query, items) =>
        new Promise((done) => {
          const matches = items
            .map((label, index) => ({ index, label }))
            .filter(({ label }) => label.toLowerCase().includes(query.toLowerCase()))
            .map(({ index }) => ({ index, score: 0, positions: [] }));
          answer = () => done(matches);
        }),
    });
    await user.keyboard("{Control>}k{/Control}");
    await user.type(await screen.findByRole("combobox"), "settings{Enter}");
    expect(screen.queryByRole("dialog")).not.toBeNull();
    answer();
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(await screen.findByRole("tab", { name: /Settings/, selected: true })).toBeDefined();
  });

  it("palette : la recherche garde le focus qu'elle vient de prendre", async () => {
    const { user } = setup();
    await screen.findByRole("heading", { name: "Collections", level: 1 });
    await user.tab();
    await user.keyboard("{Control>}k{/Control}");
    await user.type(await screen.findByRole("combobox"), "search{Enter}");
    const field = await screen.findByRole("searchbox", { name: /Search/ });
    // Radix rend le focus après coup.
    await new Promise((resolve) => setTimeout(resolve, 20));
    expect(document.activeElement).toBe(field);
  });

  it("un dialogue ouvert retient les raccourcis", async () => {
    const requestSend = vi.fn(async () => 1);
    const context = setup({ requestSend });
    const { user } = context;
    await openHealth(context);
    await tabTo(context, screen.getAllByRole("button", { name: "Diagnostics" }).at(-1)!);
    await user.keyboard("{Enter}");
    await screen.findByRole("dialog");
    const count = document.querySelectorAll('[role="tab"][id^="uf-tab-"]').length;
    await user.keyboard("{Control>}w{/Control}{Control>}t{/Control}{Control>}{Enter}{/Control}");
    expect(document.querySelectorAll('[role="tab"][id^="uf-tab-"]')).toHaveLength(count);
    expect(requestSend).not.toHaveBeenCalled();
    expect(screen.getByRole("dialog")).toBeTruthy();
  });

  it("un tableau s'édite au clavier : ajout, ordre, retrait", async () => {
    const context = setup();
    const { user } = context;
    await openHealth(context);
    const names = () =>
      screen
        .queryAllByRole("textbox", { name: "Name" })
        .map((input) => (input as HTMLInputElement).value);
    const add = screen.getByRole("button", { name: "Add a parameter" });
    await tabTo(context, add);
    await user.keyboard("{Enter}a{Enter}b");
    expect(names()).toEqual(["a", "b"]);
    await user.keyboard("{Alt>}{ArrowUp}{/Alt}");
    expect(names()).toEqual(["b", "a"]);
    // Le focus suit la ligne déplacée.
    expect((document.activeElement as HTMLInputElement).value).toBe("b");
    for (const left of [["a"], []]) {
      const remove = screen.getAllByRole("button", { name: "Remove row" })[0]!;
      await tabTo(context, remove);
      await user.keyboard("{Enter}");
      expect(names()).toEqual(left);
    }
    expect(document.activeElement).toBe(add);
  });
});
