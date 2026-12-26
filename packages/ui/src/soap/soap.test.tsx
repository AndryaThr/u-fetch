import { currentCompletions, startCompletion } from "@codemirror/autocomplete";
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { screen, waitFor, within } from "@testing-library/react";
import { basicSetup } from "codemirror";
import { describe, expect, it, vi } from "vitest";
import type { SoapHint, XmlResponse } from "../bindings";
import { file, health, openRequest, setup, stubLayout } from "../testApp";
import { axeViolations } from "../testing";
import type { Transport } from "../transport";
import { xmlWith } from "./SoapPanel";

stubLayout();

const hint = (name: string, extra: Partial<SoapHint> = {}): SoapHint => ({
  name,
  doc: null,
  children: [],
  attributes: [],
  values: [],
  ...extra,
});

const SERVICES = {
  doc: "Catalogue",
  missing: ["types.xsd"],
  services: [
    {
      name: "CatalogService",
      doc: null,
      ports: [
        {
          name: "CatalogPort12",
          address: "http://localhost/soap",
          version: "1.2",
          operations: [{ name: "GetProduct", doc: "Lit un produit", action: "urn:catalog#Get" }],
        },
      ],
    },
  ],
};

/** Ouvre une requête SOAP. */
async function openSoap(fields: Record<string, unknown>, overrides: Partial<Transport> = {}) {
  const { method: _method, ...base } = file("Health") as Record<string, never>;
  const draft = { ...base, soapVersion: "1.1", envelope: "<a/>", ...fields };
  const context = setup({ requestRead: async () => draft as never, ...overrides });
  await openRequest(context);
  const panel = screen.getByRole("tabpanel", { name: "Envelope" });
  await within(panel).findByRole("textbox", { name: "SOAP envelope" });
  return { ...context, panel };
}

describe("SOAP (plan 46)", () => {
  it("l'éditeur propose les éléments, attributs et valeurs du schéma", async () => {
    const language = xmlWith([
      hint("c:Order", { children: ["c:id", "c:kind"], attributes: ["lang"] }),
      hint("c:id"),
      hint("c:kind", { values: ["BOOK", "TOOL"] }),
    ]);
    const suggest = async (text: string) => {
      const anchor = text.indexOf("|");
      const view = new EditorView({
        state: EditorState.create({
          doc: text.replace("|", ""),
          selection: { anchor },
          extensions: [basicSetup, language],
        }),
      });
      try {
        startCompletion(view);
        await waitFor(() => expect(currentCompletions(view.state)).not.toEqual([]));
        return currentCompletions(view.state).map((option) => option.label);
      } finally {
        view.destroy();
      }
    };
    expect(await suggest("<c:Order><|</c:Order>")).toEqual(
      expect.arrayContaining(["c:id", "c:kind"]),
    );
    expect(await suggest("<c:Order |></c:Order>")).toContain("lang");
    expect(await suggest("<c:Order><c:kind>|</c:kind></c:Order>")).toEqual(
      expect.arrayContaining(["BOOK", "TOOL"]),
    );
  });

  it("choisit une opération, génère l'enveloppe et montre les écarts", async () => {
    const soapGenerate = vi.fn<Transport["soapGenerate"]>().mockResolvedValue("<generated/>");
    const { panel, user, requests, container } = await openSoap(
      { wsdl: "specs/catalog.wsdl" },
      {
        soapDescribe: async () => SERVICES,
        soapGenerate,
        soapValidate: async (_collectionId, _path, request) =>
          (request as { envelope: string }).envelope === "<generated/>"
            ? []
            : [
                {
                  line: 1,
                  column: 2,
                  element: "a",
                  code: "xml-invalid",
                  args: { message: "bad", line: "1", column: "2" },
                },
              ],
      },
    );
    const diagnostics = await within(panel).findByRole("list", {
      name: "Differences with the schema",
    });
    await user.click(within(diagnostics).getByRole("button", { name: "1:2" }));
    expect(document.activeElement).toBe(
      within(panel).getByRole("textbox", { name: "SOAP envelope" }),
    );

    await user.click(await within(panel).findByRole("button", { name: "Services" }));
    const services = within(panel).getByRole("region", { name: "Services" });
    expect(within(services).getByText("Schemas not found: types.xsd")).toBeTruthy();
    expect(await axeViolations(container)).toEqual([]);
    await user.click(within(services).getByRole("button", { name: "GetProduct" }));
    await user.click(within(panel).getByRole("checkbox", { name: "with optional elements" }));
    await user.click(within(panel).getByRole("button", { name: "Generate the envelope" }));
    await within(panel).findByText("The envelope follows the schema of GetProduct.");
    expect(soapGenerate.mock.lastCall?.[3]).toBe(true);
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        url: "https://example.test/health",
        soapVersion: "1.2",
        action: "urn:catalog#Get",
        envelope: "<generated/>",
        soap: { service: "CatalogService", port: "CatalogPort12", operation: "GetProduct" },
      }),
    );
  });

  it("règle la sécurité et les pièces jointes", async () => {
    const { panel, user, requests, container } = await openSoap({});
    await user.click(within(panel).getByRole("button", { name: "Options" }));
    await user.type(within(panel).getByLabelText("WS-Security: user name"), "ana");
    const certificate = "WS-Security, signature: certificate (PEM)";
    await user.type(within(panel).getByLabelText(certificate), "client.crt");
    await user.click(within(panel).getByRole("button", { name: "Add an attachment" }));
    await user.type(
      within(panel).getByRole("combobox", { name: "File of the collection" }),
      "a.png",
    );
    expect(await axeViolations(container)).toEqual([]);
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        soap: {
          // Le format exige les deux chemins dès que la signature existe.
          security: { username: "ana", signature: { privateKey: "", certificate: "client.crt" } },
          attachments: [{ id: "file", src: "a.png" }],
        },
      }),
    );
  });

  it("montre la Fault et l'arbre, et crée une assertion XPath", async () => {
    const answer: XmlResponse = {
      fault: {
        code: "soap:Client",
        subcode: null,
        reason: "Produit inconnu",
        actor: null,
        detail: "<id>9</id>",
      },
      pretty: "<e>\n  <id>9</id>\n</e>\n",
      nodes: [
        { depth: 0, name: "e", path: "/e", text: null },
        { depth: 1, name: "id", path: "/e/id", text: "9" },
      ],
      truncated: false,
      json: '{"id":"9"}',
    };
    const responseJsonpath = vi
      .fn<Transport["responseJsonpath"]>()
      .mockResolvedValue({ values: ["9"], more: false });
    const { user, requests, container } = await openSoap(
      {},
      {
        responseXml: async () => answer,
        responseJsonpath,
        assertionGenerate: async (path) => `// ${path}`,
        requestSend: async (_collectionId, _path, _request, _save, onEvent) => {
          const headers = [{ name: "Content-Type", value: "text/xml" }];
          const meta = {
            status: 500,
            reason: "",
            headers,
            size: 20,
            timings: {},
            setCookies: [],
            fileName: "response.bin",
            restarted: false,
          };
          queueMicrotask(() => onEvent({ event: "done", meta } as never));
          return 1;
        },
      },
    );
    await user.click(screen.getByRole("button", { name: "Send" }));
    await user.click(await screen.findByRole("tab", { name: "Fault" }));
    expect(screen.getByText("Produit inconnu")).toBeTruthy();
    await user.click(screen.getByRole("tab", { name: "Tree" }));
    await user.click(screen.getByRole("button", { name: "id" }));
    expect((screen.getByRole("textbox", { name: "XPath" }) as HTMLInputElement).value).toBe(
      "/e/id",
    );
    expect(await axeViolations(container)).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Generate an assertion" }));
    await user.click(await screen.findByRole("menuitem", { name: "Equals" }));
    await waitFor(() =>
      expect(requests.files.get(health.path)).toMatchObject({
        scripts: { postResponse: "// /e/id" },
      }),
    );
    expect(responseJsonpath).toHaveBeenCalledWith(1, "/e/id");
  });
});
