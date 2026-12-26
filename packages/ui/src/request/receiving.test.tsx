import { act, screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it, vi } from "vitest";
import type { ExecEvent, ResponseMeta } from "../bindings";
import { openRequest, setup, stubLayout } from "../testApp";
import type { Transport } from "../transport";
import { reduceResponse, type ResponseViewState } from "./response";

stubLayout();

const META: ResponseMeta = {
  status: 200,
  reason: "OK",
  version: "HTTP/1.1",
  headers: [{ name: "Content-Type", value: "application/octet-stream" }],
  size: 1000,
  timings: {
    namelookup: 0,
    connect: 0,
    appconnect: 0,
    pretransfer: 0,
    starttransfer: 0,
    total: 1,
  },
  remoteIp: null,
  url: "https://h/big.iso",
  redirects: 0,
  onDisk: false,
  compressedSize: null,
  setCookies: [],
  tlsUnverified: false,
  fileName: "big.iso",
  restarted: false,
};
const LARGE: ExecEvent = {
  event: "large",
  name: "big.iso",
  kind: "application/octet-stream",
  size: 5 * 1024 ** 3,
  received: 0,
};

/** Requête ouverte, dont le test émet les événements. */
async function open(overrides: Partial<Transport> = {}) {
  const emitters: ((event: ExecEvent) => void)[] = [];
  const sent: boolean[] = [];
  const calls: unknown[][] = [];
  const context = setup({
    requestSend: async (_collection, _path, _request, save, onEvent) => {
      sent.push(save);
      emitters.push(onEvent);
      return emitters.length;
    },
    requestContinue: async (execId, save, onEvent) => {
      calls.push(["continue", execId, save]);
      emitters.push(onEvent);
      return emitters.length;
    },
    requestAccept: async (execId) => {
      calls.push(["accept", execId]);
    },
    requestCancel: async (execId) => {
      calls.push(["cancel", execId]);
    },
    responseSave: async (...args) => {
      calls.push(["save", ...args]);
      return true;
    },
    ...overrides,
  });
  await openRequest(context);
  const emit = (event: ExecEvent) => act(async () => emitters.at(-1)!(event));
  return { ...context, emit, sent, calls };
}

describe("gros fichiers (plan 82)", () => {
  it("attend une décision, puis reçoit sans enregistrer", async () => {
    const { user, emit, calls } = await open({
      freeSpace: async () => 1024 ** 3,
    });
    await user.click(await screen.findByRole("button", { name: "Send" }));
    await emit(LARGE);
    const alert = await screen.findByRole("alert");
    expect(within(alert).getByText("big.iso")).toBeTruthy();
    expect(within(alert).getByText(/5\.00 GB/)).toBeTruthy();
    expect(await within(alert).findByText(/not have enough room/)).toBeTruthy();
    await user.click(within(alert).getByRole("button", { name: "Receive anyway" }));
    expect(calls).toContainEqual(["accept", 1]);
    expect(screen.queryByRole("alert")).toBeNull();
    await emit({ event: "progress", down: 1024 ** 3, up: 0, total: 5 * 1024 ** 3 });
    expect(screen.getByText(/1\.00 GB of 5\.00 GB received/)).toBeTruthy();
    expect(screen.getByRole("progressbar", { name: "Progress" })).toBeTruthy();
  });

  it("« Envoyer et enregistrer » demande le fichier sans autre question", async () => {
    const chosen = vi.fn<Transport["requestReceive"]>().mockResolvedValueOnce(null);
    const { user, emit, sent } = await open({ requestReceive: chosen });
    await user.click(await screen.findByRole("button", { name: "Other ways to send" }));
    await user.click(await screen.findByRole("menuitem", { name: "Send and save to a file" }));
    expect(sent).toEqual([true]);
    await emit(LARGE);
    // Aucun fichier choisi : la question reste posée.
    expect(chosen).toHaveBeenCalledWith(1, "big.iso");
    const alert = await screen.findByRole("alert");
    let saved: (place: string) => void = () => {};
    chosen.mockReturnValueOnce(new Promise((resolve) => (saved = resolve)));
    await user.click(within(alert).getByRole("button", { name: "Save to a file" }));
    expect(screen.getByText(/Saving “big\.iso”/)).toBeTruthy();
    await emit({ event: "done", meta: { ...META, saved: "/tmp/x" } });
    await act(async () => saved("D:/big.iso"));
    expect(screen.getByText("D:/big.iso")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Save" })).toBeNull();
  });

  it("garde une réponse coupée, et demande la suite", async () => {
    const { user, emit, calls } = await open();
    await user.click(await screen.findByRole("button", { name: "Send" }));
    const partial = {
      error: { code: "http-timeout", args: { received: 1000 } },
      expected: 4000,
      resumable: true,
    };
    await emit({ event: "done", meta: { ...META, partial } });
    const cut = () => screen.getByText("Incomplete response.");
    expect(cut().closest("p")!.textContent).toMatch(/1,000 B of 3\.91 kB.*timed out/);
    await user.click(screen.getByRole("button", { name: "Change the timeout" }));
    const timeout = () => document.activeElement!.closest("label")?.textContent;
    await waitFor(() => expect(timeout()).toMatch(/timeout/i));

    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(calls).toContainEqual(["continue", 1, false]);
    await emit({
      event: "failed",
      error: { code: "http-resume-refused", args: { status: 503 } },
    });
    // Le début reste affiché, avec la raison du refus.
    expect(cut()).toBeTruthy();
    expect(screen.getByText(/refused to send the rest \(status 503\)/)).toBeTruthy();

    await user.click(screen.getByRole("button", { name: "Resume" }));
    expect(calls.filter(([name]) => name === "continue")).toHaveLength(2);
    await emit({ event: "done", meta: { ...META, restarted: true } });
    expect(screen.getByText(/received again from the start/)).toBeTruthy();
  });

  it("montre un texte qui arrive encore, puis ce qui en reste", async () => {
    const { user, emit, calls } = await open();
    await user.click(await screen.findByRole("button", { name: "Send" }));
    await emit({ event: "text", text: "ligne 1\n" });
    await emit({ event: "text", text: "ligne 2\n" });
    const text = screen.getByRole("region", { name: "Text received so far" });
    expect(text.textContent).toBe("ligne 1\nligne 2\n");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(calls).toContainEqual(["cancel", 1]);
    const partial = { error: null, expected: null, resumable: false };
    await emit({ event: "done", meta: { ...META, partial } });
    expect(screen.getByText("Stopped before the end.")).toBeTruthy();
    expect(screen.queryByRole("button", { name: "Resume" })).toBeNull();
  });

  it("présente un contenu binaire par une fiche, et une image par son aperçu", async () => {
    URL.createObjectURL = () => "blob:image";
    URL.revokeObjectURL = () => {};
    const readBody = async () => new Response(new Uint8Array([1, 0, 2, 3]));
    const { user, emit, calls } = await open({ readBody });
    await user.click(await screen.findByRole("button", { name: "Send" }));
    await emit({ event: "done", meta: META });
    await user.click(await screen.findByRole("button", { name: "Save" }));
    expect(calls).toContainEqual(["save", 1, "big.iso", null]);

    await user.click(screen.getByRole("button", { name: "Send" }));
    const headers = [{ name: "Content-Type", value: "image/png" }];
    await emit({ event: "done", meta: { ...META, headers, fileName: "a.png" } });
    expect(await screen.findByRole("img", { name: "a.png" })).toBeTruthy();
  });

  it("mesure le débit et garde la fin d'un long texte", () => {
    let state: ResponseViewState = { phase: "sending", stages: {} };
    const at = (down: number, now: number) =>
      (state = reduceResponse(state, { event: "progress", down, up: 0, total: 9000 }, now));
    at(0, 0);
    at(400, 100);
    expect(state.progress!.rate).toBeUndefined();
    at(1000, 1000);
    expect(state.progress!.rate).toBe(1000);
    at(4000, 2000);
    expect(state.progress!.rate).toBeCloseTo(1800);
    for (let i = 0; i < 5; i++)
      state = reduceResponse(state, { event: "text", text: String(i).repeat(90_000) });
    expect(state.live).toHaveLength(200_000);
    expect(state.live!.endsWith("4")).toBe(true);
  });
});
