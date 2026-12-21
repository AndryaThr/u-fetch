import { cleanup, fireEvent, render, screen, waitFor, within } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { App } from "../App";
import type { CommitRow, GraphPage } from "../bindings";
import { collectionInfo, fakeCollections, fakeTransport, fakeTrees } from "../testing";

afterEach(cleanup);

const commit = (id: string, parents: string[], message: string): CommitRow => ({
  id,
  short: id.slice(0, 7),
  parents,
  author: "Zoé",
  date: 1_700_000_000,
  message,
  refs: id === "m000000aa" ? ["HEAD -> main"] : [],
});

const page: GraphPage = {
  commits: [
    commit("m000000aa", ["b000000aa", "f000000aa"], "Merge feature"),
    commit("f000000aa", ["a000000aa"], "feat: f"),
  ],
  lanes: [
    {
      column: 0,
      color: 0,
      width: 2,
      edges: [
        { from: 0, to: 0, color: 0, top: false },
        { from: 0, to: 1, color: 1, top: false },
      ],
    },
    {
      column: 1,
      color: 1,
      width: 2,
      edges: [
        { from: 0, to: 0, color: 0, top: true },
        { from: 1, to: 1, color: 1, top: true },
      ],
    },
  ],
};

describe("git : graphe et diff (plan 21)", () => {
  it("dessine le graphe et affiche le diff d'un commit", async () => {
    const asked: string[] = [];
    const collections = fakeCollections([collectionInfo("C1", "Shop")]);
    const trees = fakeTrees({ C1: [] });
    const transport = fakeTransport({
      ...collections.transport,
      ...trees.transport,
      gitGraph: async () => page,
      gitCommitDiff: async (_collectionId, id) => {
        asked.push(id);
        return [
          {
            path: "collection/a.req.yaml",
            oldPath: null,
            status: "M",
            additions: 1,
            deletions: 1,
            binary: false,
            patch: "@@ -1 +1 @@\n-url: a\n+url: b\n",
          },
        ];
      },
    });
    render(() => <App transport={transport} />);
    fireEvent.click(await screen.findByRole("button", { name: "Shop" }));
    fireEvent.click(await screen.findByRole("button", { name: "Git" }));
    const dialog = await screen.findByRole("dialog", { name: "Git" });
    expect(await within(dialog).findByText("Merge feature", { exact: false })).toBeTruthy();
    expect(within(dialog).getByText("HEAD -> main")).toBeTruthy();
    const svgs = dialog.querySelectorAll("svg.uf-git-graph");
    expect(svgs.length).toBe(2);
    expect(svgs[0]!.querySelectorAll("line").length).toBe(2);
    expect(svgs[1]!.querySelector("circle")!.getAttribute("cx")).toBe("18");

    fireEvent.click(within(dialog).getByRole("button", { name: "Show commit m000000" }));
    await waitFor(() => expect(asked).toEqual(["m000000aa"]));
    const added = await within(dialog).findByText("+url: b", { exact: false });
    expect(added.classList.contains("uf-diff-add")).toBe(true);
  });
});
