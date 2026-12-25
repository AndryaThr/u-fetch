import { fireEvent, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { file, openRequest, setup, stubLayout } from "./testApp";
import { axeViolations, collectionInfo, fakeCollections } from "./testing";

stubLayout();

describe("accessibilité des écrans", () => {
  it("collection, recherche et paramètres", async () => {
    const context = setup();
    const { user, container } = context;
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    await screen.findByRole("tree");
    expect(await axeViolations(container)).toEqual([]);
    await user.keyboard("{Control>}{Shift>}f{/Shift}{/Control}");
    await within(screen.getByRole("main")).findByRole("searchbox");
    expect(await axeViolations(container)).toEqual([]);
    await user.keyboard("{Control>},{/Control}");
    await screen.findByRole("heading", { name: "Settings", level: 1 });
    expect(await axeViolations(container)).toEqual([]);
  });

  it("chaque onglet d'une requête, et la réponse", async () => {
    const context = setup();
    const { user, container } = context;
    await openRequest(context);
    await user.click(screen.getByRole("button", { name: "Send" }));
    await screen.findByText("200 OK");
    const count = within(screen.getByRole("tablist", { name: "Request sections" })).getAllByRole(
      "tab",
    ).length;
    expect(count).toBe(7);
    for (let index = 0; index < count; index += 1) {
      const list = screen.getByRole("tablist", { name: "Request sections" });
      await user.click(within(list).getAllByRole("tab")[index]!);
      expect(await axeViolations(container)).toEqual([]);
    }
  });

  it("requête SOAP", async () => {
    const context = setup({
      requestRead: async () => file("Health", { soapVersion: "1.1", envelope: "<a/>" }),
    });
    await openRequest(context);
    await screen.findByRole("textbox", { name: "SOAP envelope" });
    expect(await axeViolations(context.container)).toEqual([]);
  });

  it("palette et dialogue : le focus y entre, y reste et revient", async () => {
    const context = setup();
    const { user } = context;
    const opener = await screen.findByRole("button", { name: "New collection" });
    opener.focus();
    await user.keyboard("{Enter}");
    const dialog = await screen.findByRole("dialog");
    for (let i = 0; i < 12; i += 1) {
      await user.tab();
      expect(dialog.contains(document.activeElement)).toBe(true);
    }
    expect(await axeViolations(dialog)).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(document.activeElement).toBe(opener));
    await user.keyboard("{Control>}k{/Control}");
    const palette = await screen.findByRole("dialog");
    expect(palette.contains(document.activeElement)).toBe(true);
    expect(await axeViolations(palette)).toEqual([]);
    await user.keyboard("{Escape}");
    await waitFor(() => expect(document.activeElement).toBe(opener));
  });

  it("rend le focus à l'arbre après un dialogue ouvert par le menu d'une ligne", async () => {
    const context = setup();
    const { user } = context;
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree");
    const more = within(tree).getByRole("button", { name: "Health" });
    await user.click(more);
    await user.click(await screen.findByRole("menuitem", { name: /Delete/ }));
    await screen.findByRole("dialog");
    await user.keyboard("{Escape}");
    await waitFor(() => expect(document.activeElement).toBe(tree));
  });
});

describe("favoris de l'accueil", () => {
  it("se réordonnent au clavier et par glisser", async () => {
    const collections = fakeCollections([
      collectionInfo("C0", "Zoo"),
      ...["Un", "Deux", "Trois"].map((name) => ({
        ...collectionInfo(name, name),
        favorite: true,
      })),
    ]);
    const { user } = setup(collections.transport);
    await screen.findByRole("main");
    const card = (name: string) =>
      within(screen.getByRole("main")).findByRole("button", { name: new RegExp(`^${name}`) });
    const names = () =>
      within(screen.getByRole("main"))
        .getAllByRole("listitem")
        .map((item) => /^(Un|Deux|Trois|Zoo)/.exec(item.textContent)?.[0]);
    (await card("Un")).focus();
    expect(names()).toEqual(["Un", "Deux", "Trois", "Zoo"]);
    await user.keyboard("{Alt>}{ArrowDown}{/Alt}");
    await waitFor(() => expect(names()).toEqual(["Deux", "Un", "Trois", "Zoo"]));
    expect(await screen.findByText("Un moved to position 2.")).toBeTruthy();
    expect(document.activeElement).toBe(await card("Un"));

    const dataTransfer = { setData: () => {}, effectAllowed: "" };
    const item = async (name: string) => (await card(name)).closest("li")!;
    fireEvent.dragStart(await item("Trois"), { dataTransfer });
    fireEvent.drop(await item("Deux"), { dataTransfer });
    await waitFor(() => expect(names()).toEqual(["Trois", "Deux", "Un", "Zoo"]));
  });
});

describe("requête HTTP", () => {
  it("choisit la méthode dans un menu, et suit les paramètres entre URL et tableau", async () => {
    const context = setup();
    const { user } = context;
    const url = (await openRequest(context)) as HTMLInputElement;
    await user.click(screen.getByRole("button", { name: "Choose a method" }));
    await user.click(await screen.findByRole("menuitem", { name: "PATCH" }));
    expect(screen.getByRole<HTMLInputElement>("textbox", { name: "Method" }).value).toBe("PATCH");

    fireEvent.change(url, { target: { value: "http://h/p?a=1&b=2" } });
    await user.click(screen.getByRole("checkbox", { name: "Enable a" }));
    expect(url.value).toBe("http://h/p?b=2");
    await user.click(screen.getByRole("button", { name: "Bulk edit" }));
    const text = screen.getByRole<HTMLTextAreaElement>("textbox", { name: "Bulk edit" });
    expect(text.value).toBe("# a: 1\nb: 2");
    fireEvent.change(text, { target: { value: "a: {{token}}\n# b: 2" } });
    expect(url.value).toBe("http://h/p?a={{token}}");
    await user.click(screen.getByRole("button", { name: "Bulk edit" }));
    expect(screen.getByRole<HTMLInputElement>("checkbox", { name: "Enable b" }).checked).toBe(
      false,
    );
  });
});
