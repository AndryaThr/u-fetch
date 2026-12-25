import { describe, expect, it } from "vitest";
import {
  fullUrl,
  listedParams,
  pathParamNames,
  paramsFromUrl,
  splitUrl,
  syncPathParams,
  urlWithParams,
} from "./url";

describe("URL et paramètres", () => {
  it("découpe base, requête et fragment", () => {
    expect(splitUrl("https://h/a?x=1#frag")).toEqual({
      base: "https://h/a",
      query: "x=1",
      hash: "#frag",
    });
    expect(splitUrl("https://h/a")).toEqual({ base: "https://h/a", query: null, hash: "" });
    expect(splitUrl("https://h/a?#")).toEqual({ base: "https://h/a", query: "", hash: "#" });
  });

  it("lit les paramètres : décodage, valeurs vides, doublons, sans '='", () => {
    const rows = paramsFromUrl("http://h/p?a=1&b=%C3%A9+x&a=2&flag&empty=");
    expect(rows.map((r) => [r.name, r.value])).toEqual([
      ["a", "1"],
      ["b", "é x"],
      ["a", "2"],
      ["flag", ""],
      ["empty", ""],
    ]);
    expect(rows.every((r) => r.enabled)).toBe(true);
    expect(paramsFromUrl("http://h/p")).toEqual([]);
    expect(paramsFromUrl("http://h/p?%")).toHaveLength(1);
  });

  it("garde description et champs inconnus d'une ligne existante", () => {
    const previous = [{ name: "a", value: "old", description: "note", future: 1 }];
    expect(paramsFromUrl("http://h/?a=new", previous)).toEqual([
      { name: "a", value: "new", enabled: true, description: "note", future: 1 },
    ]);
  });

  it("reconstruit l'URL depuis les lignes actives, fragment compris", () => {
    const rows = [
      { name: "a", value: "1 2", enabled: true },
      { name: "off", value: "x", enabled: false },
      { name: "b", value: "é&", enabled: true },
      { name: "", value: "ignoré", enabled: true },
      { name: "flag", value: "", enabled: true },
    ];
    expect(urlWithParams("http://h/p?old=1#frag", rows)).toBe(
      "http://h/p?a=1%202&b=%C3%A9%26&flag=#frag",
    );
    expect(urlWithParams("http://h/p?old=1", [])).toBe("http://h/p");
  });

  it("fait l'aller-retour sans perte pour des valeurs déjà encodées", () => {
    const original = "http://h/p?q=a%20b&z=%7B%7D";
    expect(urlWithParams(original, paramsFromUrl(original))).toBe("http://h/p?q=a%20b&z=%7B%7D");
  });

  it("laisse les variables telles quelles : le cœur les remplace à l'envoi", () => {
    const url = urlWithParams("{{base}}/p", [{ name: "t", value: "a {{token}}&{{b}}" }]);
    expect(url).toBe("{{base}}/p?t=a%20{{token}}%26{{b}}");
    expect(paramsFromUrl(url)[0]?.value).toBe("a {{token}}&{{b}}");
  });

  it("garde une ligne désactivée, à sa place, quand l'URL est retouchée", () => {
    const off = { name: "a", value: "1", enabled: false };
    const previous = [{ name: "x", value: "1" }, off, { name: "y", value: "2" }];
    const names = (url: string) => paramsFromUrl(url, previous).map((row) => row.name);
    expect(names("http://h/?x=1&y=3")).toEqual(["x", "a", "y"]);
    expect(names("http://h/")).toEqual(["a"]);
    expect(paramsFromUrl("http://h/?a=5", [off])).toEqual([
      off,
      { name: "a", value: "5", enabled: true },
    ]);
  });

  it("réunit les paramètres de l'URL et ceux qu'un fichier range à part", () => {
    const params = [
      { name: "page", value: "1" },
      { name: "off", value: "2", enabled: false },
    ];
    expect(fullUrl("http://h/p?q=a", params)).toBe("http://h/p?q=a&page=1");
    expect(listedParams("http://h/p?q=a", params).map((row) => row.name)).toEqual([
      "q",
      "page",
      "off",
    ]);
    // Déjà d'accord : l'écriture de la personne n'est pas touchée.
    expect(fullUrl("http://h/p?page=1&&", params)).toBe("http://h/p?page=1&&");
    expect(fullUrl("http://h/p")).toBe("http://h/p");
  });

  it("trouve les paramètres de chemin sans confondre le port ni la requête", () => {
    expect(pathParamNames("http://h:8080/users/:id/posts/:slug?x=:no#:no")).toEqual(["id", "slug"]);
    expect(pathParamNames("{{baseUrl}}/a/:one/b/:one")).toEqual(["one"]);
    expect(pathParamNames("http://h:8080/")).toEqual([]);
  });

  it("synchronise les paramètres de chemin en gardant les valeurs", () => {
    const old = [{ name: "id", value: "42", description: "numéro" }];
    expect(syncPathParams("http://h/users/:id/:other", old)).toEqual([
      { name: "id", value: "42", enabled: true, description: "numéro" },
      { name: "other", value: "", enabled: true },
    ]);
    expect(syncPathParams("http://h/users/:id", old)).toEqual([
      { name: "id", value: "42", enabled: true, description: "numéro" },
    ]);
  });
});
