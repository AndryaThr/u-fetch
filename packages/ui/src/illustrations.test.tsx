import { cleanup, render, waitFor } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { Illustration, ILLUSTRATIONS } from "./illustrations";

afterEach(cleanup);

describe("illustrations", () => {
  it("chacune se charge, décorative et aux couleurs du thème", async () => {
    for (const name of ILLUSTRATIONS) {
      const { container, unmount } = render(() => <Illustration name={name} />);
      const box = container.firstElementChild!;
      expect(box.getAttribute("aria-hidden")).toBe("true");
      await waitFor(() => expect(box.querySelector("svg"), name).not.toBeNull());
      expect(box.innerHTML).toContain("currentColor");
      expect(box.innerHTML).toContain("var(--uf-color-");
      unmount();
    }
  });
});
