import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { AgentEvent } from "../bindings";
import { setup, stubLayout } from "../testApp";

stubLayout();

const server = { url: "http://127.0.0.1:7341/mcp", token: "jeton-du-serveur" };

function withServer() {
  let tell: (event: AgentEvent) => void = () => {};
  const agentServerAnswer = vi.fn(async () => {});
  const agentServerSync = vi.fn(async () => server);
  const context = setup({
    agentServerSync,
    agentServerAnswer,
    onAgentEvent: async (listener) => {
      tell = listener;
    },
    agentCalls: async () => [
      { at: 1, client: "claude-code", tool: "send_request", params: '{"id":"R1"}', error: null },
      { at: 0, client: "claude-code", tool: "delete_request", params: "{}", error: "mcp-mode" },
    ],
  });
  const ask = (id: string, tool: string) =>
    act(() =>
      tell({
        type: "ask",
        id,
        client: "claude-code",
        collection: "Shop",
        tool,
        summary: '{"a":1}',
      }),
    );
  return {
    ...context,
    ask,
    agentServerAnswer,
    agentServerSync,
    tell: (e: AgentEvent) => act(() => tell(e)),
  };
}

describe("serveur MCP de l'application", () => {
  it("n'est lancé que si l'utilisateur l'active, puis montre comment s'y connecter", async () => {
    const { settings, user, agentServerSync } = withServer();
    await screen.findAllByRole("button", { name: /Shop/ });
    await new Promise((done) => setTimeout(done, 500));
    expect(agentServerSync).not.toHaveBeenCalled();
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    await user.click(screen.getAllByRole("button", { name: /^Settings/ })[0]!);
    expect(screen.queryByRole("region", { name: "MCP server" })).toBeNull();
    act(() => settings.replace({ mcpServer: { enabled: true } }));
    await waitFor(() => expect(agentServerSync).toHaveBeenCalledOnce());
    await user.click(screen.getByRole("button", { name: "Agents and assistant" }));
    const pane = await screen.findByRole("region", { name: "MCP server" });
    expect(within(pane).getByLabelText("Address")).toHaveProperty("value", server.url);
    expect(within(pane).getByLabelText("Token")).toHaveProperty("type", "password");
    expect(await within(pane).findByText("send_request")).toBeTruthy();
    expect(within(pane).getByText(/delete_request/).textContent).toContain("mcp-mode");
  });

  it("demande l'accord une action à la fois ; fermer, c'est refuser", async () => {
    const { ask, tell, user, agentServerAnswer } = withServer();
    await screen.findAllByRole("button", { name: /Shop/ });
    ask("1", "create_request");
    ask("2", "delete_request");
    ask("3", "import");
    const dialog = await screen.findByRole("dialog", { name: "Allow this agent action?" });
    expect(dialog.textContent).toContain("create_request");
    expect(document.activeElement).toBe(within(dialog).getByRole("button", { name: "Refuse" }));
    await user.click(within(dialog).getByRole("button", { name: "Allow" }));
    expect(agentServerAnswer).toHaveBeenLastCalledWith("1", true);
    expect((await screen.findByRole("dialog")).textContent).toContain("delete_request");
    await user.keyboard("{Escape}");
    expect(agentServerAnswer).toHaveBeenLastCalledWith("2", false);
    expect((await screen.findByRole("dialog")).textContent).toContain("import");
    // Répondu dans une autre fenêtre, ou trop tard.
    tell({ type: "done", id: "3" });
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(agentServerAnswer).toHaveBeenCalledTimes(2);
  });
});
