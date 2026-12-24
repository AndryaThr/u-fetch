import { screen, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import type { InspectEntry, Inspection } from "../bindings";
import { openRequest, setup, stubLayout } from "../testApp";

const entry = (change: Partial<InspectEntry>): InspectEntry => ({
  at: 1,
  kind: "frame",
  sent: true,
  text: "",
  binary: false,
  size: 0,
  frame: null,
  stream: null,
  ...change,
});

const INSPECTION: Inspection = {
  connection: {
    remoteIp: "::1",
    remotePort: 443,
    localIp: null,
    localPort: null,
    reused: true,
  },
  tls: {
    version: "TLSv1.3",
    cipher: "TLS_AES_256_GCM_SHA384",
    alpn: "h2",
    certificates: [
      {
        subject: "CN=localhost",
        issuer: "CN=test CA",
        serial: "01",
        notBefore: 0,
        notAfter: 1,
        names: ["localhost", "127.0.0.1"],
        sha256: "abcd",
      },
    ],
  },
  entries: [
    entry({ frame: "HEADERS", stream: 1, text: "len=5, hend=1, eos=1", size: 5 }),
    entry({ kind: "headers", text: "GET / HTTP/2\r\nA: b\r\n" }),
    entry({ kind: "data", sent: false, binary: true, text: btoa("\u0000A"), size: 2 }),
  ],
  truncated: false,
};

describe("inspection d'un envoi (plan 49)", () => {
  stubLayout();

  it("montre la connexion, le certificat, les trames et les octets", async () => {
    const context = setup({ responseInspection: async () => INSPECTION });
    const { user } = context;
    await user.click(await openRequest(context));
    await user.keyboard("{Control>}{Enter}{/Control}");
    await user.click(await screen.findByRole("tab", { name: "Inspection" }));
    const connection = await screen.findByRole("region", { name: "Connection" });
    expect(connection.textContent).toContain("[::1]:443");
    const tls = screen.getByRole("region", { name: "TLS" });
    expect(tls.textContent).toContain("TLS_AES_256_GCM_SHA384");
    expect(tls.textContent).toContain("localhost, 127.0.0.1");
    const exchange = screen.getByRole("region", { name: "Exchange" });
    await user.selectOptions(within(exchange).getByRole("combobox"), "frames");
    expect(within(exchange).getAllByRole("button")).toHaveLength(1);
    expect(exchange.textContent).toContain("HEADERS · 1");
    await user.selectOptions(within(exchange).getByRole("combobox"), "bytes");
    await user.click(within(exchange).getAllByRole("button")[1]!);
    expect(exchange.querySelector("pre")!.textContent).toMatch(/00 41/);
  });
});
