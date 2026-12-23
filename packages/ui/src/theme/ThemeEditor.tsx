import { useEffect, useRef, useState } from "react";
import type { Theme } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Input, Select, Textarea } from "../ui/field";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { applyScheme, cuesOf } from "./apply";
import { contrastIssues } from "./contrast";
import { schemeOf } from "./themes";

const METHODS = ["get", "post", "put", "patch", "delete", "head", "options"];
const STATUSES = ["1xx", "2xx", "3xx", "4xx", "5xx"];

type Section = "colors" | "syntax";

/** Ligne d'un jeton : pastille de couleur + valeur hexadécimale modifiable. */
function TokenField({
  token,
  value,
  disabled,
  onChange,
}: {
  token: string;
  value: string;
  disabled: boolean;
  onChange: (value: string) => void;
}) {
  const { i18n } = useApp();
  const { t } = i18n;
  const picker = /^#[0-9a-fA-F]{6}$/.test(value) ? value : "#000000";
  return (
    <div className="flex items-center gap-2">
      <span className="w-36 shrink-0 truncate font-editor text-fg-muted">{token}</span>
      <input
        type="color"
        className="size-8 shrink-0 cursor-pointer rounded border border-border bg-bg p-0"
        aria-label={t("theme-colour-picker", { token })}
        value={picker}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
      />
      <Input
        className="w-32 font-editor"
        aria-label={t("theme-hex", { token })}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
      />
    </div>
  );
}

/**
 * Éditeur visuel des schémas de couleurs (plan 10) : choisit un schéma, édite
 * ses jetons avec aperçu et contraste WCAG en direct, duplique un schéma
 * intégré, importe un thème VS Code et exporte le YAML.
 */
export function ThemeEditor() {
  const { i18n, themes, transport } = useApp();
  const { t } = i18n;
  const list = useSignal(themes.list);
  const themeError = useSignal(themes.error);
  const [active, setActive] = useState("");
  const [draft, setDraft] = useState<Theme>();
  const [note, setNote] = useState<string>();
  const [importText, setImportText] = useState("");
  const preview = useRef<HTMLDivElement>(null);

  const selected = active || (list[0]?.id ?? "");
  const info = list.find((item) => item.id === selected);
  const readOnly = info?.source === "builtin";
  const unsaved = selected !== "" && !info && draft !== undefined;

  useEffect(() => {
    if (!selected || draft) return;
    let cancelled = false;
    void themes
      .get(selected)
      .then((theme) => {
        if (!cancelled) setDraft(theme);
      })
      .catch(() => {
        if (!cancelled) setDraft(undefined);
      });
    return () => {
      cancelled = true;
    };
  }, [selected, draft, themes]);

  useEffect(() => {
    if (preview.current && draft) applyScheme(preview.current, schemeOf(draft));
  }, [draft]);

  const choose = async (id: string) => {
    setActive(id);
    setNote(undefined);
    try {
      setDraft(await themes.get(id));
    } catch {
      setDraft(undefined);
    }
  };

  const uniqueId = (base: string) => {
    const taken = new Set(list.map((item) => item.id));
    let id = base;
    let n = 2;
    while (taken.has(id)) id = `${base}-${n++}`;
    return id;
  };

  const setToken = (section: Section, token: string, value: string) => {
    setDraft(
      (current) => current && { ...current, [section]: { ...current[section], [token]: value } },
    );
  };

  const duplicate = () => {
    if (!draft) return;
    const id = uniqueId(`${selected}-copie`);
    setActive(id);
    setDraft({
      ...draft,
      name: draft.name ? `${draft.name} (copie)` : id,
      extends: null,
    });
    setNote(t("theme-duplicated"));
  };

  const createNew = async () => {
    try {
      const base = await themes.get("u-fetch-light");
      setActive(uniqueId("mon-theme"));
      setDraft({ ...base, name: t("theme-new-name") });
      setNote(t("theme-new-note"));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const save = async () => {
    if (!draft || readOnly) return;
    try {
      await themes.save(selected, draft);
      setNote(t("theme-saved"));
      try {
        setDraft(await themes.get(selected));
      } catch {
        // le schéma est enregistré ; le rechargement est un confort
      }
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const remove = async () => {
    if (!draft || info?.source !== "user") return;
    try {
      await themes.remove(selected);
      setNote(t("theme-deleted"));
      const next = list.find((item) => item.id !== selected);
      if (next) {
        setActive(next.id);
        setDraft(await themes.get(next.id));
      } else {
        setActive("");
        setDraft(undefined);
      }
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const slug = (name: string | null | undefined) => {
    const base = (name ?? "")
      .toLowerCase()
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "");
    return base || "vscode";
  };

  const importVscode = async () => {
    if (!importText.trim()) return;
    try {
      const theme = await themes.importVscode(importText);
      setActive(uniqueId(slug(theme.name)));
      setDraft(theme);
      setImportText("");
      setNote(t("theme-imported"));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const exportYaml = async () => {
    if (!draft || !info) return;
    try {
      const yaml = await themes.exportYaml(selected);
      await transport.saveText(`${selected}.yaml`, yaml);
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const scheme = draft ? schemeOf(draft) : {};
  const cues = cuesOf(scheme);
  const issues = draft ? contrastIssues(scheme, selected) : [];

  return (
    <Pane className="shrink-0 border-b border-border" aria-labelledby="uf-theme-editor">
      <PaneHeader className="px-5">
        <PaneTitle id="uf-theme-editor">{t("theme-editor-title")}</PaneTitle>
      </PaneHeader>
      <div className="flex flex-col gap-4 px-5 pb-5">
        <div className="flex flex-wrap items-end gap-2">
          <label className="flex flex-col gap-1">
            <span>{t("theme-select")}</span>
            <Select className="w-64" value={selected} onChange={(e) => void choose(e.target.value)}>
              {selected !== "" && !list.some((item) => item.id === selected) && (
                <option value={selected}>{selected}</option>
              )}
              {list.map((item) => (
                <option key={item.id} value={item.id}>
                  {`${item.name} (${t(item.source === "builtin" ? "theme-source-builtin" : "theme-source-user")})`}
                </option>
              ))}
            </Select>
          </label>
          <Button onClick={() => void createNew()}>{t("theme-new")}</Button>
          <Button disabled={!draft} onClick={duplicate}>
            {t("theme-duplicate")}
          </Button>
          <Button variant="primary" disabled={!draft || readOnly} onClick={() => void save()}>
            {t("theme-save")}
          </Button>
          <Button variant="danger" disabled={info?.source !== "user"} onClick={() => void remove()}>
            {t("theme-delete")}
          </Button>
          <Button disabled={!info} onClick={() => void exportYaml()}>
            {t("theme-export")}
          </Button>
        </div>

        {draft && (
          <>
            <div className="flex flex-wrap items-end gap-2">
              <label className="flex flex-col gap-1">
                <span>{t("theme-id")}</span>
                <Input
                  className="w-56 font-editor"
                  value={selected}
                  disabled={!unsaved}
                  onChange={(e) => setActive(e.target.value)}
                />
              </label>
              <label className="flex flex-col gap-1">
                <span>{t("theme-name")}</span>
                <Input
                  className="w-56"
                  value={draft.name ?? ""}
                  disabled={readOnly}
                  onChange={(e) =>
                    setDraft((current) => current && { ...current, name: e.target.value })
                  }
                />
              </label>
            </div>
            {readOnly && <p className="text-fg-muted">{t("theme-builtin-readonly")}</p>}
            {note && <p role="status">{note}</p>}
            {themeError && (
              <p role="alert" className="text-danger">
                {i18n.error(themeError)}
              </p>
            )}

            <div className="grid gap-4 lg:grid-cols-2">
              <section className="flex flex-col gap-2" aria-label={t("theme-preview")}>
                <h3 className="font-semibold">{t("theme-preview")}</h3>
                <div
                  ref={preview}
                  role="group"
                  aria-label={t("theme-preview")}
                  className="rounded-md border border-border"
                >
                  <div
                    className="flex flex-col gap-2 rounded-md p-4"
                    style={{ background: "var(--uf-color-bg)", color: "var(--uf-color-fg)" }}
                  >
                    <p>{t("theme-preview-text")}</p>
                    <p style={{ color: "var(--uf-color-fg-muted)" }}>{t("theme-preview-muted")}</p>
                    <p className="flex flex-wrap gap-3 text-[0.85em]">
                      {METHODS.map((method) => {
                        const token = `method.${method}`;
                        const shape = cues.shapes[token];
                        const label = cues.labels[token] ?? method.toUpperCase();
                        return (
                          <span
                            key={method}
                            className="font-bold"
                            style={{ color: `var(--uf-color-method-${method})` }}
                          >
                            {shape && <span aria-hidden>{`${shape} `}</span>}
                            {label}
                          </span>
                        );
                      })}
                    </p>
                    <p className="flex flex-wrap gap-3 text-[0.85em]">
                      {STATUSES.map((bucket) => {
                        const token = `status.${bucket}`;
                        const shape = cues.shapes[token];
                        const label = cues.labels[token] ?? bucket;
                        return (
                          <span
                            key={bucket}
                            className="font-bold"
                            style={{ color: `var(--uf-color-${token.replace(".", "-")})` }}
                          >
                            {shape && <span aria-hidden>{`${shape} `}</span>}
                            {label}
                          </span>
                        );
                      })}
                    </p>
                    <p className="font-editor text-[0.85em]">
                      <span style={{ color: "var(--uf-syntax-keyword)" }}>{"const"}</span>{" "}
                      <span style={{ color: "var(--uf-syntax-property)" }}>{"answer"}</span>
                      {" = "}
                      <span style={{ color: "var(--uf-syntax-number)" }}>{"42"}</span>
                      {"; "}
                      <span style={{ color: "var(--uf-syntax-comment)" }}>{"// result"}</span>
                    </p>
                  </div>
                </div>
              </section>
              <section className="flex flex-col gap-2" aria-label={t("theme-contrast")}>
                <h3 className="font-semibold">{t("theme-contrast")}</h3>
                {issues.length === 0 ? (
                  <p className="text-success">{t("theme-contrast-ok")}</p>
                ) : (
                  <ul className="list-inside list-disc text-danger">
                    {issues.map((issue) => (
                      <li key={`${issue.foreground} ${issue.background}`}>
                        {t("theme-contrast-issue", {
                          foreground: issue.foreground,
                          background: issue.background,
                          ratio: issue.ratio.toFixed(2),
                          minimum: issue.minimum.toFixed(1),
                        })}
                      </li>
                    ))}
                  </ul>
                )}
              </section>
            </div>

            <div className="grid gap-4 lg:grid-cols-2">
              <details>
                <summary>{t("theme-colors")}</summary>
                <div className="mt-2 grid gap-1">
                  {Object.entries(draft.colors ?? {})
                    .sort(([a], [b]) => a.localeCompare(b))
                    .map(([token, value]) => (
                      <TokenField
                        key={token}
                        token={token}
                        value={value}
                        disabled={readOnly}
                        onChange={(next) => setToken("colors", token, next)}
                      />
                    ))}
                </div>
              </details>
              <details>
                <summary>{t("theme-syntax")}</summary>
                <div className="mt-2 grid gap-1">
                  {Object.entries(draft.syntax ?? {})
                    .sort(([a], [b]) => a.localeCompare(b))
                    .map(([token, value]) => (
                      <TokenField
                        key={token}
                        token={token}
                        value={value}
                        disabled={readOnly}
                        onChange={(next) => setToken("syntax", token, next)}
                      />
                    ))}
                </div>
              </details>
            </div>

            <details>
              <summary>{t("theme-import")}</summary>
              <div className="mt-2 flex flex-col gap-2">
                <Textarea
                  aria-label={t("theme-import")}
                  rows={4}
                  className="font-editor"
                  placeholder={t("theme-import-placeholder")}
                  value={importText}
                  onChange={(e) => setImportText(e.target.value)}
                />
                <Button disabled={!importText.trim()} onClick={() => void importVscode()}>
                  {t("theme-import-action")}
                </Button>
              </div>
            </details>
          </>
        )}
      </div>
    </Pane>
  );
}
