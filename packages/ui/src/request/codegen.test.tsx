import { screen, waitFor, within } from "@testing-library/react";
import { expect, it, vi } from "vitest";
import { openRequest, setup, stubLayout } from "../testApp";

stubLayout();

it("la liste des générateurs vient du registre et les options sont transmises", async () => {
  const codegenGenerators = vi.fn(async () => [
    { code: "curl", label: null },
    { code: "swift", label: null },
    { code: "plugin:demo", label: "Mon générateur" },
  ]);
  const codegen = vi.fn(async (..._args: unknown[]) => "print('bonjour')");
  const context = setup({ codegenGenerators, codegen });
  await openRequest(context);
  await context.user.click(screen.getByRole("button", { name: "Code as…" }));
  const dialog = await screen.findByRole("complementary", { name: "Side panel" });
  const generator = await within(dialog).findByRole("combobox", { name: "Language" });
  await waitFor(() => expect(within(generator).getAllByRole("option")).toHaveLength(3));
  expect(within(generator).getByRole("option", { name: "Mon générateur" })).toBeTruthy();

  await context.user.selectOptions(generator, "swift");
  await waitFor(() => {
    expect(codegen.mock.calls.at(-1)![3]).toBe("swift");
  });

  await context.user.selectOptions(
    within(dialog).getByRole("combobox", { name: "Indentation" }),
    "4",
  );
  await context.user.selectOptions(
    within(dialog).getByRole("combobox", { name: "Variables" }),
    "placeholders",
  );
  await waitFor(() => {
    const last = codegen.mock.calls.at(-1)!;
    expect(last[3]).toBe("swift");
    expect(last[4]).toEqual({ indent: 4, variables: "placeholders" });
  });
  await within(dialog).findByText("print('bonjour')");
});
