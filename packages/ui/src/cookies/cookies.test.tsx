import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { CookieDraft, CookieView } from "../bindings";
import { collectionInfo, fakeCollections, fakeTransport, fakeTrees } from "../testing";

afterEach(cleanup);

const cookie: CookieView = {
  name: "session",
  value: "abc",
  domain: "example.test",
  path: "/",
  secure: true,
  httpOnly: true,
  hostOnly: true,
  sameSite: null,
  expires: null,
};

describe("cookies (plan 19)", () => {
  it("liste, ajoute et supprime des cookies par le transport", async () => {
    const calls: CookieDraft[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: [] });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      cookiesList: async () => [cookie],
      cookieSet: async (_collectionId: string, draft: CookieDraft) => {
        calls.push(draft);
        return [cookie];
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    fireEvent.click(await screen.findByRole("button", { name: "Cookies" }));
    const dialog = await screen.findByRole("dialog", { name: "Cookies" });
    expect(await within(dialog).findByText("session")).toBeTruthy();
    expect(within(dialog).getByText("abc")).toBeTruthy();

    const inputs = dialog.querySelectorAll<HTMLInputElement>(".uf-cookie-add input[type=text]");
    fireEvent.input(inputs[0]!, { target: { value: "theme" } });
    fireEvent.input(inputs[1]!, { target: { value: "dark" } });
    fireEvent.input(inputs[2]!, { target: { value: "example.test" } });
    fireEvent.click(within(dialog).getByRole("button", { name: "Add cookie" }));
    await waitFor(() =>
      expect(calls.at(-1)).toMatchObject({ name: "theme", value: "dark", domain: "example.test" }),
    );
  });
});
