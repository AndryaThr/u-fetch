import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { GitAsk, GitOverview, Question } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";

stubLayout();

const question: Question = {
  kind: "passphrase",
  repository: "/work/shop",
  subject: "/home/ada/.ssh/id_ed25519",
  fingerprint: null,
  text: "Enter passphrase for key '/home/ada/.ssh/id_ed25519':",
  again: true,
  agent: true,
};

/** Application dont le test pose lui-même les questions de git. */
async function asking(extra: Parameters<typeof setup>[0] = {}) {
  let tell: ((event: GitAsk) => void) | undefined;
  const gitAskAnswer = vi.fn(async () => {});
  const context = setup({
    onGitAsk: async (listener) => {
      tell = listener;
    },
    gitAskAnswer,
    ...extra,
  });
  await waitFor(() => expect(tell).toBeDefined());
  const ask = (id: string, change: Partial<Question> = {}) =>
    act(() => tell!({ type: "ask", id, question: { ...question, ...change } }));
  return {
    ...context,
    gitAskAnswer,
    ask,
    done: (id: string) => act(() => tell!({ type: "done", id })),
  };
}

describe("questions de git (plan 85)", () => {
  it("montre le dépôt et la clé, transmet la réponse et ferme quand git n'attend plus", async () => {
    const { user, ask, done, gitAskAnswer } = await asking();
    ask("1");
    const dialog = await screen.findByRole("dialog", { name: "Passphrase of an SSH key" });
    expect(dialog.textContent).toContain("/work/shop");
    expect(dialog.textContent).toContain("id_ed25519");
    expect(within(dialog).getByRole("alert").textContent).toMatch(/refused/);
    expect(await axeViolations(dialog)).toEqual([]);
    await user.type(within(dialog).getByLabelText("Passphrase"), "secret");
    await user.click(within(dialog).getByRole("checkbox"));
    await user.click(within(dialog).getByRole("button", { name: "Continue" }));
    expect(gitAskAnswer).toHaveBeenLastCalledWith("1", "secret", true);

    ask("2", { kind: "username", again: false, agent: false });
    await screen.findByRole("dialog", { name: "Sign in to the repository" });
    done("2");
    await waitFor(() => expect(screen.queryByRole("dialog")).toBeNull());
    expect(gitAskAnswer).toHaveBeenCalledTimes(1);
  });

  it("un serveur inconnu ne s'accepte pas d'une touche en trop", async () => {
    const { user, ask, gitAskAnswer } = await asking();
    ask("1", { kind: "hostKey", fingerprint: "ED25519 SHA256:abc", again: false, agent: false });
    const dialog = await screen.findByRole("dialog", { name: "Unknown server" });
    expect(dialog.textContent).toContain("ED25519 SHA256:abc");
    await user.keyboard("{Enter}");
    expect(gitAskAnswer).toHaveBeenLastCalledWith("1", null, false);
    ask("2", { kind: "hostKey", again: false, agent: false });
    await user.click(await screen.findByRole("button", { name: "Accept this server" }));
    expect(gitAskAnswer).toHaveBeenLastCalledWith("2", "yes", false);
  });

  it("le fetch de fond ne demande rien ; un clic relance avec les questions", async () => {
    const quiets: boolean[] = [];
    const { user, settings } = await asking({
      gitRemotes: async () => [{ name: "origin", url: "ssh://git.test/a" }],
      gitFetch: async (_id, _remote, _prune, quiet) => {
        quiets.push(quiet);
        if (quiet) throw { code: "git-sign-in-needed", args: { message: "" } };
        return {} as GitOverview;
      },
    });
    const [collection] = await screen.findAllByRole("button", { name: /Shop/ });
    await user.click(collection!);
    act(() => settings.replace({ git: { autoFetch: true } }));
    await user.click(await screen.findByRole("button", { name: "Sign-in required" }));
    await waitFor(() => expect(quiets).toEqual([true, false]));
    await waitFor(() =>
      expect(screen.queryByRole("button", { name: "Sign-in required" })).toBeNull(),
    );
  });
});
