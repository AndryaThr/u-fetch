import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";
import { Icon, icons, PROTOCOLS, type IconName } from "./icons";

afterEach(cleanup);

describe("icônes", () => {
  it("chaque rôle du registre pointe vers un composant", () => {
    for (const [name, component] of Object.entries(icons)) {
      expect(typeof component, name).toBe("function");
      const { container, unmount } = render(() => <Icon name={name as IconName} />);
      expect(container.querySelector("svg"), name).not.toBeNull();
      unmount();
    }
  });

  it("chaque protocole connu a son icône", () => {
    for (const protocol of PROTOCOLS) expect(icons).toHaveProperty([`protocol.${protocol}`]);
  });

  it("est décorative sans libellé", () => {
    const { container } = render(() => <Icon name="action.send" />);
    const icon = container.firstElementChild!;
    expect(icon.getAttribute("aria-hidden")).toBe("true");
    expect(icon.getAttribute("aria-label")).toBeNull();
  });

  it("porte son libellé comme nom accessible et infobulle", () => {
    const { getByRole } = render(() => <Icon name="status.error" label="Erreur" />);
    const icon = getByRole("img", { name: "Erreur" });
    expect(icon.getAttribute("title")).toBe("Erreur");
    expect(icon.getAttribute("aria-hidden")).toBeNull();
  });
});
