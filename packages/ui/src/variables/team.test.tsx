import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { EnvironmentView } from "../bindings";
import { axeViolations, fakeVariables } from "../testing";
import { openRequest, setup, stubLayout } from "../testApp";

stubLayout();

function environment(id: string, name: string, path: string, secret: string): EnvironmentView {
  const variables = [
    { name: secret, secret: true, enabled: true, overridden: false, defined: false },
    { name: "plain", secret: false, enabled: true, overridden: false, defined: true },
  ];
  return {
    id,
    name,
    color: null,
    protected: false,
    active: id === "E1",
    path,
    draft: { format: 1, id, name, color: null, protected: false, variables },
    variables,
  };
}

async function openTeam(context: ReturnType<typeof setup>) {
  await openRequest(context);
  await context.user.click(screen.getByRole("button", { name: "Manage variables" }));
  const dialog = await screen.findByRole("dialog");
  await context.user.click(within(dialog).getByRole("button", { name: "Team secrets" }));
  return dialog;
}

const dev = () => environment("E1", "Dev", "environments/dev.yaml", "token");
const prod = () => environment("E2", "Prod", "environments/prod.yaml", "apiKey");

describe("secrets d’équipe", () => {
  it("masque, affiche puis enregistre une valeur avec confirmation", async () => {
    const variables = fakeVariables(
      { active: "E1", environments: [dev()] },
      { files: ["environments/dev.secrets.age"] },
    );
    const context = setup(variables.transport);
    const dialog = await openTeam(context);
    const field = (await within(dialog).findByLabelText("New value for token")) as HTMLInputElement;
    expect(field.type).toBe("password");
    expect(await axeViolations(dialog)).toEqual([]);
    await context.user.type(field, "s3cret");
    await context.user.click(within(dialog).getByRole("button", { name: "Show" }));
    expect(field.type).toBe("text");
    expect(field.value).toBe("s3cret");
    await context.user.click(within(dialog).getByRole("button", { name: "Hide" }));
    expect(field.type).toBe("password");
    await context.user.click(within(dialog).getByRole("button", { name: "Save team secrets" }));
    await waitFor(() =>
      expect(variables.teamSecrets.get("environments/dev.yaml::token")).toBe("s3cret"),
    );
    const confirmation = await within(dialog).findByRole("status");
    expect(confirmation.textContent).toContain("Team secrets saved for “Dev”.");
    expect(within(dialog).queryByDisplayValue("s3cret")).toBeNull();
    const cleared = within(dialog).getByLabelText("New value for token") as HTMLInputElement;
    expect(cleared.value).toBe("");
    expect(cleared.type).toBe("password");
    expect(variables.calls).toContainEqual([
      "teamSecretSet",
      "C1",
      "environments/dev.yaml",
      "token",
      "s3cret",
    ]);
  });

  it("choisit l’environnement et retire un secret après confirmation", async () => {
    const variables = fakeVariables(
      { active: "E1", environments: [dev(), prod()] },
      {
        files: ["environments/dev.secrets.age", "environments/prod.secrets.age"],
      },
    );
    const context = setup(variables.transport);
    const dialog = await openTeam(context);
    const select = within(dialog).getByLabelText("Environment") as HTMLSelectElement;
    expect(select.value).toBe("E1");
    await context.user.selectOptions(select, "E2");
    const prodField = (await within(dialog).findByLabelText(
      "New value for apiKey",
    )) as HTMLInputElement;
    await context.user.type(prodField, "valeur-prod");
    await context.user.click(within(dialog).getByRole("button", { name: "Save team secrets" }));
    await waitFor(() =>
      expect(variables.teamSecrets.get("environments/prod.yaml::apiKey")).toBe("valeur-prod"),
    );
    expect(within(dialog).getByRole("status").textContent).toContain("Prod");

    await context.user.selectOptions(select, "E1");
    const devField = await within(dialog).findByLabelText("New value for token");
    await context.user.type(devField, "valeur-dev");
    await context.user.click(within(dialog).getByRole("button", { name: "Save team secrets" }));
    await waitFor(() =>
      expect(variables.teamSecrets.get("environments/dev.yaml::token")).toBe("valeur-dev"),
    );
    await context.user.click(
      within(dialog).getByRole("button", { name: "Remove token from team secrets" }),
    );
    const confirmation = await screen.findByRole("dialog", { name: "Remove team secret" });
    expect(confirmation.textContent).toContain("Remove “token” from the team secrets of Dev?");
    await context.user.click(
      within(confirmation).getByRole("button", { name: "Remove team secret" }),
    );
    await waitFor(() =>
      expect(variables.teamSecrets.has("environments/dev.yaml::token")).toBe(false),
    );
    expect(variables.calls).toContainEqual([
      "teamSecretSet",
      "C1",
      "environments/dev.yaml",
      "token",
      null,
    ]);
    expect(variables.team().files).toEqual(["environments/prod.secrets.age"]);
    expect(within(dialog).getByRole("status").textContent).toContain("Secret “token” removed");
  });

  it("ajoute puis retire un destinataire", async () => {
    const variables = fakeVariables({ active: "E1", environments: [dev()] });
    const context = setup(variables.transport);
    const dialog = await openTeam(context);
    await context.user.type(within(dialog).getByLabelText("Recipient name"), "Ada");
    await context.user.type(within(dialog).getByLabelText("Public key (age1…)"), "age1adapublique");
    await context.user.click(within(dialog).getByRole("button", { name: "Add recipient" }));
    await waitFor(() =>
      expect(variables.team().recipients).toEqual([{ name: "Ada", publicKey: "age1adapublique" }]),
    );
    expect(within(dialog).getByText("Ada")).toBeTruthy();
    await context.user.click(within(dialog).getByRole("button", { name: "Remove" }));
    await waitFor(() => expect(variables.team().recipients).toEqual([]));
    expect(variables.calls).toContainEqual(["teamRecipientRemove", "C1", "age1adapublique"]);
  });
});
