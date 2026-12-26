import { screen, waitFor, within } from "@testing-library/react";
import { expect, test, vi } from "vitest";
import type { FeedbackDraft } from "../bindings";
import { setup, stubLayout } from "../testApp";

stubLayout();

const text = { title: "The panel closes", message: "It closes by itself." };

async function open(context: ReturnType<typeof setup>) {
  await context.user.click(await screen.findByRole("button", { name: "Send feedback" }));
  return screen.findByRole("dialog", { name: "Send feedback" });
}

async function fill(context: ReturnType<typeof setup>, dialog: HTMLElement) {
  await context.user.type(within(dialog).getByLabelText("Title"), text.title);
  await context.user.type(within(dialog).getByLabelText("Message"), text.message);
}

const send = (dialog: HTMLElement) => within(dialog).getByRole("button", { name: "Send" });

test("only what is written or ticked is sent, and the number is shown", async () => {
  const feedbackSend = vi.fn(async (_draft: FeedbackDraft, _elapsed: number) => ({
    ticket: "UF-ABCD-2345",
  }));
  const context = setup({ feedbackSend });
  const dialog = await open(context);
  await fill(context, dialog);
  // Les valeurs sont montrées, la case reste vide sur le bureau.
  expect(within(dialog).getByText("Windows x86_64")).toBeTruthy();
  const box = within(dialog).getByRole("checkbox") as HTMLInputElement;
  expect(box.checked).toBe(false);
  expect(feedbackSend).not.toHaveBeenCalled();
  await context.user.click(send(dialog));
  await screen.findByText("UF-ABCD-2345");
  expect(feedbackSend.mock.calls[0]![0]).toEqual({
    ...text,
    kind: "bug",
    steps: "",
    expected: "",
    actual: "",
    email: "",
    technical: null,
  });
});

test("the ticked technical information is sent as shown, and a remark has no steps", async () => {
  const feedbackSend = vi.fn(async (_draft: FeedbackDraft, _elapsed: number) => ({ ticket: "x" }));
  const context = setup({ feedbackSend });
  const dialog = await open(context);
  await context.user.type(within(dialog).getByLabelText(/^Steps/), "1. Open");
  await context.user.click(within(dialog).getByRole("radio", { name: "Remark" }));
  expect(within(dialog).queryByLabelText(/^Steps/)).toBeNull();
  await fill(context, dialog);
  await context.user.click(within(dialog).getByRole("checkbox"));
  await context.user.click(send(dialog));
  await waitFor(() => expect(feedbackSend).toHaveBeenCalled());
  expect(feedbackSend.mock.calls[0]![0]).toMatchObject({
    steps: "",
    technical: { version: "1.2.3", system: "Windows x86_64", language: "en" },
  });
});

test("a secret is shown before anything leaves", async () => {
  const feedbackSend = vi.fn(async () => ({ ticket: "x" }));
  const finding = { path: "message", line: 1, column: 1, rule: "github-pat", fingerprint: "f" };
  const context = setup({ feedbackSend, feedbackCheck: async () => [finding] });
  const dialog = await open(context);
  await fill(context, dialog);
  await context.user.click(send(dialog));
  expect((await within(dialog).findByRole("alert")).textContent).toContain("Message : GitHub");
  expect(feedbackSend).not.toHaveBeenCalled();
  await context.user.click(within(dialog).getByRole("button", { name: "Send anyway" }));
  await waitFor(() => expect(feedbackSend).toHaveBeenCalledOnce());
});

test("without a server the draft is kept and nothing leaves later", async () => {
  const feedbackSend = vi.fn(async () => {
    throw { code: "feedback-unreachable", args: {} };
  });
  const context = setup({ feedbackSend });
  const dialog = await open(context);
  await fill(context, dialog);
  await context.user.click(send(dialog));
  await within(dialog).findByText(/cannot be reached/);
  await context.user.click(within(dialog).getByRole("button", { name: "Cancel" }));
  const again = await open(context);
  expect((within(again).getByLabelText("Title") as HTMLInputElement).value).toBe(text.title);
  expect(feedbackSend).toHaveBeenCalledOnce();
});

test("an installation can hide feedback", async () => {
  setup({ feedbackInfo: async () => null });
  await screen.findByRole("button", { name: "Help" });
  expect(screen.queryByRole("button", { name: "Send feedback" })).toBeNull();
});

test("an error's details fill a bug report with its code only", async () => {
  const context = setup({
    openExternal: async () => {
      throw {
        code: "io",
        args: { path: "/home/ada/secret", message: "denied", host: "private.example" },
      };
    },
  });
  await context.user.click(await screen.findByRole("button", { name: "Help" }));
  await context.user.click(await screen.findByRole("button", { name: "Details" }));
  const details = await screen.findByRole("dialog", { name: "Error details" });
  await context.user.click(within(details).getByRole("button", { name: "Send feedback" }));
  const dialog = await screen.findByRole("dialog", { name: "Send feedback" });
  const actual = within(dialog).getByLabelText(/^What happened/) as HTMLTextAreaElement;
  expect(actual.value).toBe("Error shown: io");
});
