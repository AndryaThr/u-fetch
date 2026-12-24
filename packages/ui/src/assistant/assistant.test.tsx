import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { AssistantOutcome, AssistantStatus } from "../bindings";
import { setup, stubLayout } from "../testApp";
import type { Transport } from "../transport";

stubLayout();

const active: AssistantStatus = {
  enabled: true,
  configured: true,
  provider: "ollama",
  model: "llama3.2",
  hasKey: false,
};

const outcome: AssistantOutcome = {
  text: "Voici une proposition.",
  proposals: [
    {
      id: "P1",
      path: "collection/health.req.yaml",
      kind: "request",
      before: null,
      after: "format: 1\nid: R1\nname: Health\nmethod: POST\nurl: https://example.test/health\n",
      changes: [
        {
          path: "method",
          field: "method",
          name: null,
          rest: "",
          kind: "added",
          before: null,
          after: "POST",
          patch: null,
          additions: 1,
          deletions: 0,
        },
      ],
      patch: "",
      validation: ['format-missing-field field="x"'],
    },
  ],
  steps: 2,
  inputTokens: 10,
  outputTokens: 4,
  stopped: "done",
};

async function openAssistant(context: ReturnType<typeof setup>) {
  const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
  await context.user.click(collection!);
  await context.user.click(await screen.findByRole("button", { name: "AI assistant" }));
  return screen.findByRole("dialog");
}

describe("assistant IA local (plan 63)", () => {
  it("refuse l'envoi quand il est désactivé par défaut", async () => {
    const assistantSend = vi.fn<Transport["assistantSend"]>();
    const context = setup({
      assistantStatus: async () => ({ ...active, enabled: false }),
      assistantSend,
    });
    const dialog = await openAssistant(context);
    expect(
      await within(dialog).findByText(/The assistant is disabled\. Enable it in Settings/),
    ).toBeTruthy();
    await context.user.type(within(dialog).getByLabelText("Your request"), "Bonjour");
    expect(
      (within(dialog).getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled,
    ).toBe(true);
    expect(assistantSend).not.toHaveBeenCalled();
  });

  it("envoie, montre le diff sémantique et n'applique qu'après clic", async () => {
    const assistantSend = vi.fn<Transport["assistantSend"]>().mockResolvedValue(outcome);
    const assistantApply = vi.fn<Transport["assistantApply"]>().mockResolvedValue();
    const context = setup({
      assistantStatus: async () => active,
      assistantSend,
      assistantApply,
    });
    const dialog = await openAssistant(context);
    await context.user.type(within(dialog).getByLabelText("Your request"), "Ajoute un test");
    await context.user.type(within(dialog).getByLabelText("Context (optional)"), "statut 200");
    await context.user.click(within(dialog).getByRole("button", { name: "Send" }));
    await waitFor(() => expect(assistantSend).toHaveBeenCalledTimes(1));
    expect(assistantSend.mock.lastCall?.[0]).toBe("C1");
    expect(assistantSend.mock.lastCall?.[1]).toBe("Ajoute un test");
    expect(assistantSend.mock.lastCall?.[2]).toContain("statut 200");

    expect(await within(dialog).findByText("Voici une proposition.")).toBeTruthy();
    expect(within(dialog).getByText(/collection\/health\.req\.yaml/)).toBeTruthy();
    expect(within(dialog).getByText("method")).toBeTruthy();
    expect(within(dialog).getByText("added")).toBeTruthy();
    expect(within(dialog).getByText(/To review:/)).toBeTruthy();
    expect(assistantApply).not.toHaveBeenCalled();

    await context.user.click(within(dialog).getByRole("button", { name: "Apply" }));
    await waitFor(() => expect(assistantApply).toHaveBeenCalledTimes(1));
    expect(assistantApply.mock.lastCall?.[0]).toBe("C1");
    expect(assistantApply.mock.lastCall?.[1]).toBe("collection/health.req.yaml");
    expect(assistantApply.mock.lastCall?.[2]).toContain("method: POST");
    expect(await within(dialog).findByText(/Applied: collection\/health\.req\.yaml/)).toBeTruthy();
  });

  it("ignore une proposition sans l'appliquer", async () => {
    const assistantApply = vi.fn<Transport["assistantApply"]>().mockResolvedValue();
    const context = setup({
      assistantStatus: async () => active,
      assistantSend: async () => outcome,
      assistantApply,
    });
    const dialog = await openAssistant(context);
    await context.user.type(within(dialog).getByLabelText("Your request"), "Ajoute un test");
    await context.user.click(within(dialog).getByRole("button", { name: "Send" }));
    await within(dialog).findByText("Voici une proposition.");
    await context.user.click(within(dialog).getByRole("button", { name: "Ignore" }));
    expect(within(dialog).queryByText("Voici une proposition.")).toBeTruthy();
    expect(within(dialog).queryByRole("button", { name: "Apply" })).toBeNull();
    expect(assistantApply).not.toHaveBeenCalled();
  });
});
