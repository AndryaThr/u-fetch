import { cleanup, fireEvent, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "./App";
import type { Transport } from "./transport";

const transport = (systemLanguage: string): Transport => ({
  appInfo: async () => ({ name: "u-fetch", version: "1.2.3", systemLanguage }),
  uiReady: async () => {},
});

afterEach(cleanup);

describe("App", () => {
  it("affiche les informations reçues par le transport, dans la langue du système", async () => {
    render(() => <App transport={transport("fr")} />);
    expect(await screen.findByText("Version 1.2.3")).toBeTruthy();
    expect(screen.getByText("Langue")).toBeTruthy();
  });

  it("change de langue à chaud", async () => {
    render(() => <App transport={transport("en")} />);
    await screen.findByText("Version 1.2.3");
    expect(screen.getByText("Language")).toBeTruthy();
    fireEvent.change(screen.getByRole("combobox"), { target: { value: "es" } });
    expect(await screen.findByText("Versión 1.2.3")).toBeTruthy();
    expect(screen.getByText("Idioma")).toBeTruthy();
  });
});
