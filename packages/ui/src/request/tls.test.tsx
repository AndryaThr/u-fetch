import { screen, waitFor, within } from "@testing-library/react";
import { expect, it } from "vitest";
import { openRequest, setup, stubLayout } from "../testApp";

stubLayout();

const warning = "TLS verification is off: the server may be an impostor.";

it("la vérification TLS coupée se voit dans la requête puis dans la réponse", async () => {
  const context = setup();
  await openRequest(context);
  expect(screen.queryByText(warning)).toBeNull();

  const tabs = screen.getByRole("tablist", { name: "Request sections" });
  await context.user.click(within(tabs).getByRole("tab", { name: "Settings" }));
  const verify = await screen.findByRole("combobox", { name: "Verify TLS certificates" });
  await context.user.selectOptions(verify, "false");
  await screen.findByText(warning);

  await context.user.click(screen.getByRole("button", { name: "Send" }));
  await screen.findByText("TLS not verified");

  await context.user.selectOptions(verify, "");
  await waitFor(() => expect(screen.queryByText(warning)).toBeNull());
});
