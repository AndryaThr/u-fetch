import { act, screen, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ExecEvent, LlmReply, ResponseMeta } from "../bindings";
import { setup, stubLayout } from "../testApp";
import { collectionInfo, entry, fakeCollections, fakeRequests, fakeTrees } from "../testing";

const TEXT =
  "**gras** <script>x</script>\n\n![logo](https://e.test/a.png)\n\n[site](https://e.test/) [js](javascript:alert)";

const REPLY: LlmReply = {
  text: TEXT,
  reasoning: "",
  calls: [{ id: "c1", name: "weather", arguments: '{"city":"Lyon"}' }],
  model: "m-1",
  stop: "tool_calls",
  error: null,
  inputTokens: 12,
  outputTokens: 3,
  estimated: false,
  cost: 0.00123,
};

const META: ResponseMeta = {
  status: 200,
  reason: "OK",
  version: "HTTP/1.1",
  headers: [],
  size: 0,
  timings: {
    namelookup: 0,
    connect: 0,
    appconnect: 0,
    pretransfer: 0,
    starttransfer: 0,
    total: 1,
  },
  remoteIp: null,
  url: "https://api.test/",
  redirects: 0,
  onDisk: false,
  compressedSize: null,
  setCookies: [],
  fileName: "response.bin",
  restarted: false,
  tlsUnverified: false,
  llm: REPLY,
};

describe("requêtes LLM (plan 50)", () => {
  stubLayout();

  async function open() {
    const chat = entry("llm", "Chat");
    const requests = fakeRequests({
      [chat.path]: {
        format: 1,
        id: chat.id,
        name: "Chat",
        provider: "openai",
        model: "m",
        messages: [{ role: "user", content: "Hi" }],
      },
    });
    let emit: ((event: ExecEvent) => void) | undefined;
    const openExternal = vi.fn(async () => null);
    const { user } = setup({
      ...fakeCollections([collectionInfo("C1", "Shop")]).transport,
      ...fakeTrees({ C1: [chat] }).transport,
      ...requests.transport,
      requestSend: async (_collection, _path, _request, _save, onEvent) => {
        emit = onEvent;
        return 1;
      },
      openExternal,
    });
    await user.click((await screen.findAllByRole("button", { name: /Shop/ }))[0]!);
    const tree = await screen.findByRole("tree", { name: "Items of Shop" });
    await user.click(within(tree).getByRole("treeitem", { name: /Chat/ }));
    await screen.findByRole("textbox", { name: "Text of message 1" });
    const saved = () => requests.files.get(chat.path) as Record<string, unknown>;
    // L'envoi part après l'enregistrement : pas d'événement avant.
    const send = async (event: ExecEvent) => {
      await vi.waitFor(() => expect(emit).toBeDefined());
      act(() => emit!(event));
    };
    return { user, saved, openExternal, send };
  }

  it("édite la conversation et les paramètres", async () => {
    const { user, saved } = await open();
    await user.selectOptions(screen.getByRole("combobox", { name: "Provider" }), "ollama");
    await user.type(screen.getByRole("textbox", { name: "System instructions" }), "Short");
    await user.click(screen.getByRole("button", { name: "Add a message" }));
    await user.type(screen.getByRole("textbox", { name: "Text of message 2" }), "Two");
    await user.click(screen.getByRole("button", { name: "Move message 2 up" }));
    await user.type(screen.getByRole("spinbutton", { name: "Temperature" }), "0.5");
    await vi.waitFor(
      () =>
        expect(saved()).toMatchObject({
          provider: "ollama",
          system: "Short",
          messages: [{ content: "Two" }, { content: "Hi" }],
          params: { temperature: 0.5 },
        }),
      { timeout: 5_000 },
    );
    expect(screen.queryByRole("tab", { name: "Scripts" })).toBeNull();
  });

  it("montre la réponse au fil de l'eau, puis tokens, coût et outils", async () => {
    const { user, saved, openExternal, send } = await open();
    await user.click(screen.getByRole("button", { name: /^Send/ }));
    await send({ event: "stream", events: [], text: "**gr" });
    // Premier affichage : le module est chargé à la demande.
    await screen.findByText("**gr", undefined, { timeout: 10_000 });
    await send({ event: "stream", events: [], text: "as**" });
    expect((await screen.findByText("gras")).tagName).toBe("STRONG");

    await send({ event: "done", meta: META });
    const facts = await screen.findByRole("group", { name: "Model, tokens and cost" });
    expect(facts.textContent).toContain("12 tokens sent, 3 received");
    expect(facts.textContent).toContain("0.00123");
    expect(screen.getByRole("region", { name: "Requested tools" }).textContent).toContain("Lyon");

    // Ni HTML brut, ni image chargée, ni adresse de script.
    const pane = screen.getByRole("region", { name: "Response" });
    expect(pane.querySelector("script, img, a")).toBeNull();
    expect(pane.textContent).toContain("<script>x</script>");
    expect(screen.queryByRole("button", { name: "js" })).toBeNull();
    await user.click(screen.getByRole("button", { name: "site" }));
    expect(openExternal).toHaveBeenCalledWith("https://e.test/");

    await user.click(screen.getByRole("button", { name: "Continue the conversation" }));
    await vi.waitFor(
      () =>
        expect(saved().messages).toMatchObject([
          { role: "user" },
          { role: "assistant", content: TEXT, toolCalls: [{ id: "c1", name: "weather" }] },
          { role: "tool", content: "", toolCallId: "c1" },
        ]),
      { timeout: 5_000 },
    );
  });
});
