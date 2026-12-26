import { useEffect, useMemo, useState } from "react";
import type { Theme } from "../bindings";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Button } from "../ui/button";
import { Choices } from "../ui/choice";
import { ColorPicker } from "../ui/color";
import { Dialog, DialogActions } from "../ui/dialog";
import { Input, Select, Textarea } from "../ui/field";
import { AppPreview } from "./AppPreview";
import { DEFAULT_SCHEME, schemeOfFile, type Mode } from "./apply";
import { contrastIssues, luminance } from "./contrast";
import { schemeGroups, schemeOf, type SchemeGroup } from "./themes";

type Section = "colors" | "syntax";
type Drafts = Partial<Record<Mode, Theme>>;

const MODES: Mode[] = ["light", "dark"];
const other = (mode: Mode): Mode => (mode === "light" ? "dark" : "light");
const modeOf = (theme: Theme): Mode =>
  (luminance(theme.colors?.bg) ?? 1) < 0.4 ? "dark" : "light";

/** Nom traduit d'une couleur (`method.get`) ; un thème peut en avoir d'inconnues. */
export function tokenName(t: (id: string) => string, token: string): string {
  const key = `theme-token-${token.replaceAll(".", "-")}`;
  const name = t(key);
  return name === key ? token : name;
}

/** Schéma en cours de modification : un brouillon par mode. */
interface Draft {
  id: string;
  name: string;
  /** Absent : jamais enregistré, son identifiant reste modifiable. */
  group?: SchemeGroup;
  modes: Drafts;
  changed: readonly Mode[];
}

/**
 * Éditeur visuel des schémas de couleurs (plans 10 et 78), dans un dialogue : édite les
 * versions claire et sombre d'un schéma avec un aperçu et le contraste WCAG toujours
 * visibles, duplique un schéma intégré, importe un thème VS Code et exporte le YAML.
 */
export function ThemeEditor({ onClose }: { onClose(): void }) {
  const { i18n, themes, transport, settings } = useApp();
  const { t } = i18n;
  const list = useSignal(themes.list);
  const themeError = useSignal(themes.error);
  const groups = useMemo(() => schemeGroups(list), [list]);
  const [draft, setDraft] = useState<Draft>();
  const [mode, setMode] = useState<Mode>(() =>
    document.documentElement.dataset.mode === "dark" ? "dark" : "light",
  );
  const [note, setNote] = useState<string>();
  const [importText, setImportText] = useState<string>();
  /** Action en attente : elle ferait perdre des modifications. */
  const [leaving, setLeaving] = useState<() => void>();

  /** Lit les fichiers d'un schéma ; une erreur reste dans `themes.error`. */
  const read = async (group: SchemeGroup): Promise<Draft | undefined> => {
    try {
      const modes: Drafts = {};
      for (const m of MODES) if (group.files[m]) modes[m] = await themes.get(group.files[m]);
      return { id: group.id, name: group.name, group, modes, changed: [] };
    } catch {
      return undefined;
    }
  };
  const open = async (group: SchemeGroup) => {
    const next = await read(group);
    if (!next) return;
    setDraft(next);
    if (!next.modes[mode]) setMode(other(mode));
  };

  const wanted = settings.get<string>("general.colorScheme") ?? DEFAULT_SCHEME;
  const first = draft ? undefined : (groups.find((group) => group.id === wanted) ?? groups[0]);
  useEffect(() => {
    if (!first) return;
    let live = true;
    void read(first).then((next) => {
      if (!live || !next) return;
      setDraft(next);
      setMode((current) => (next.modes[current] ? current : other(current)));
    });
    return () => {
      live = false;
    };
    // `read` ne lit que des services stables.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [first]);

  /** Fait `run`, après accord s'il ferait perdre des modifications. */
  const leave = (run: () => void) => {
    if (draft?.changed.length) setLeaving(() => run);
    else run();
  };

  const readOnly = draft?.group?.source === "builtin";
  const theme = draft?.modes[mode];
  const scheme = useMemo(() => (theme ? schemeOf(theme) : undefined), [theme]);
  /** Un nouveau schéma n'en remplace jamais un autre. */
  const taken = !!draft && !draft.group && groups.some((group) => group.id === draft.id);
  const issues = scheme ? contrastIssues(scheme, draft?.id) : [];

  const uniqueId = (base: string) => {
    const taken = new Set(groups.map((group) => group.id));
    let id = base;
    for (let n = 2; taken.has(id); n++) id = `${base}-${n}`;
    return id;
  };
  const create = (id: string, name: string, modes: Drafts, message: string) => {
    setDraft({ id: uniqueId(id), name, modes, changed: MODES.filter((m) => modes[m]) });
    setMode((current) => (modes[current] ? current : other(current)));
    setNote(message);
  };
  const editMode = (edit: (theme: Theme | undefined) => Theme) =>
    setDraft(
      (current) =>
        current && {
          ...current,
          modes: { ...current.modes, [mode]: edit(current.modes[mode]) },
          changed: [...new Set([...current.changed, mode])],
        },
    );

  const createNew = async () => {
    try {
      const [light, dark] = await Promise.all(
        MODES.map((m) => themes.get(`${DEFAULT_SCHEME}-${m}`)),
      );
      create(slug(t("theme-new-name")), t("theme-new-name"), { light, dark }, t("theme-new-note"));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };
  const addMode = async () => {
    try {
      const base = await themes.get(`${DEFAULT_SCHEME}-${mode}`);
      editMode(() => base);
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const save = async () => {
    if (!draft || readOnly) return;
    try {
      for (const m of draft.changed) {
        // Un thème d'un seul fichier (sans mode dans son nom) garde ce fichier.
        const file = draft.group?.files[m] ?? `${draft.id}-${m}`;
        const name = schemeOfFile(file).mode ? `${draft.name} ${m}` : draft.name;
        await themes.save(file, { ...draft.modes[m], name });
      }
      const group = schemeGroups(themes.list()).find((item) => item.id === draft.id);
      setDraft({ ...draft, group, changed: [] });
      setNote(t("theme-saved"));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const remove = async () => {
    if (draft?.group?.source !== "user") return;
    try {
      for (const file of Object.values(draft.group.files)) await themes.remove(file);
      setDraft(undefined);
      setNote(t("theme-deleted"));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const importVscode = async () => {
    if (!importText?.trim()) return;
    try {
      const imported = await themes.importVscode(importText);
      const name = (imported.name ?? "").replace(/ (light|dark)$/i, "");
      create(slug(name), name || "VS Code", { [modeOf(imported)]: imported }, t("theme-imported"));
      setImportText(undefined);
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const exportYaml = async () => {
    const file = draft?.group?.files[mode];
    if (!file) return;
    try {
      await transport.saveText(`${file}.yaml`, await themes.exportYaml(file));
    } catch {
      // l'erreur est déjà dans `themes.error`
    }
  };

  const palette = Object.values(theme?.colors ?? {});
  const tokens = (section: Section, entries: [string, string][]) => (
    <div className="grid grid-cols-[repeat(auto-fill,minmax(300px,1fr))] gap-x-4 gap-y-1.5">
      {entries.map(([token, value]) => {
        const id = section === "syntax" ? `syntax.${token}` : token;
        const name = tokenName(t, id);
        return (
          <div key={token} className="flex items-center gap-2">
            <span className="w-36 shrink-0 truncate text-fg-muted" title={`${name} (${id})`}>
              {name}
            </span>
            <ColorPicker
              label={t("theme-colour-picker", { token: name })}
              inputLabel={t("theme-hex", { token: name })}
              value={value}
              presets={palette}
              disabled={readOnly}
              onChange={(next) =>
                editMode((edited) => ({
                  ...edited,
                  [section]: { ...edited?.[section], [token]: next },
                }))
              }
            />
          </div>
        );
      })}
    </div>
  );

  return (
    <Dialog
      title={t("theme-editor-title")}
      onClose={() => leave(onClose)}
      className="top-[4vh] h-[92vh] max-h-none w-[min(1180px,96vw)]"
    >
      <div className="flex flex-wrap items-center gap-2">
        <Select
          className="w-56"
          aria-label={t("theme-select")}
          value={draft?.id ?? ""}
          onChange={(e) => {
            const group = groups.find((item) => item.id === e.target.value);
            if (!group) return;
            leave(() => {
              setNote(undefined);
              void open(group);
            });
          }}
        >
          {draft && !groups.some((group) => group.id === draft.id) && (
            <option value={draft.id}>{draft.name}</option>
          )}
          {groups.map((group) => (
            <option key={group.id} value={group.id}>
              {`${group.name} (${t(`theme-source-${group.source}`)})`}
            </option>
          ))}
        </Select>
        <Button onClick={() => leave(() => void createNew())}>{t("theme-new")}</Button>
        <Button
          disabled={!draft}
          onClick={() => {
            if (!draft) return;
            const name = t("theme-copy-name", { name: draft.name });
            create(slug(name), name, draft.modes, t("theme-duplicated"));
          }}
        >
          {t("theme-duplicate")}
        </Button>
        <Button onClick={() => leave(() => setImportText(""))}>{t("theme-import")}</Button>
        <Button disabled={!draft?.group?.files[mode]} onClick={() => void exportYaml()}>
          {t("theme-export")}
        </Button>
        <Button
          variant="danger"
          disabled={draft?.group?.source !== "user"}
          onClick={() => void remove()}
        >
          {t("theme-delete")}
        </Button>
      </div>

      {importText !== undefined && (
        <div className="flex flex-col gap-2">
          <Textarea
            autoFocus
            aria-label={t("theme-import")}
            rows={4}
            className="font-editor"
            placeholder={t("theme-import-placeholder")}
            value={importText}
            onChange={(e) => setImportText(e.target.value)}
          />
          <div className="flex gap-2">
            <Button disabled={!importText.trim()} onClick={() => void importVscode()}>
              {t("theme-import-action")}
            </Button>
            <Button variant="ghost" onClick={() => setImportText(undefined)}>
              {t("collection-cancel")}
            </Button>
          </div>
        </div>
      )}
      {note && <p role="status">{note}</p>}
      {themeError && (
        <p role="alert" className="text-danger">
          {i18n.error(themeError)}
        </p>
      )}

      {draft && (
        <div className="flex min-h-0 flex-1 flex-col gap-4 md:flex-row-reverse">
          <section
            aria-label={t("theme-contrast")}
            className="flex min-h-0 shrink-0 flex-col gap-3 md:w-[44%]"
          >
            {scheme && <AppPreview scheme={scheme} className="h-52 shrink-0 md:h-80" />}
            <h3 className="font-semibold">{t("theme-contrast")}</h3>
            {issues.length === 0 ? (
              <p className="text-success">{t("theme-contrast-ok")}</p>
            ) : (
              <ul
                tabIndex={0}
                aria-label={t("theme-contrast")}
                className="max-h-24 min-h-0 list-inside list-disc overflow-auto text-danger md:max-h-none"
              >
                {issues.map((issue) => (
                  <li
                    key={`${issue.foreground} ${issue.background}`}
                    title={`${issue.foreground} / ${issue.background}`}
                  >
                    {t("theme-contrast-issue", {
                      foreground: tokenName(t, issue.foreground),
                      background: tokenName(t, issue.background),
                      ratio: issue.ratio.toFixed(2),
                      minimum: issue.minimum.toFixed(1),
                    })}
                  </li>
                ))}
              </ul>
            )}
          </section>
          <div className="flex min-h-0 min-w-0 flex-1 flex-col gap-3">
            <div className="flex flex-wrap items-end gap-3">
              <label className="flex flex-col gap-1">
                {t("theme-name")}
                <Input
                  className="w-44"
                  value={draft.name}
                  disabled={readOnly}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      name: e.target.value,
                      changed: MODES.filter((m) => draft.modes[m]),
                    })
                  }
                />
              </label>
              <label className="flex flex-col gap-1">
                {t("theme-id")}
                <Input
                  className="w-44 font-editor"
                  value={draft.id}
                  disabled={!!draft.group}
                  aria-invalid={taken}
                  onChange={(e) => setDraft({ ...draft, id: e.target.value })}
                />
              </label>
              <Choices
                label={t("setting-general-theme")}
                name="uf-theme-editor-mode"
                value={mode}
                options={MODES.map((m) => ({
                  value: m,
                  label: t(`setting-general-theme-option-${m}`),
                }))}
                onChange={(next: Mode) => setMode(next)}
              />
            </div>
            {taken && (
              <p role="alert" className="text-danger">
                {t("theme-id-taken")}
              </p>
            )}
            {readOnly && <p className="text-fg-muted">{t("theme-builtin-readonly")}</p>}
            {theme ? (
              <div
                tabIndex={0}
                role="region"
                aria-label={t("theme-colors")}
                className="flex min-h-0 flex-1 flex-col gap-2 overflow-auto pr-2"
              >
                {tokenGroups(theme).map(({ id, section, entries }) => (
                  <section key={id} aria-labelledby={`uf-tokens-${id}`}>
                    <h3 id={`uf-tokens-${id}`} className="py-1.5 font-semibold">
                      {t(`theme-group-${id}`)}
                    </h3>
                    {tokens(section, entries)}
                  </section>
                ))}
              </div>
            ) : (
              <div className="flex flex-col items-start gap-2">
                <p>{t("theme-mode-missing")}</p>
                <Button disabled={readOnly} onClick={() => void addMode()}>
                  {t("theme-mode-create")}
                </Button>
              </div>
            )}
          </div>
        </div>
      )}

      {leaving ? (
        <div role="alert" className="flex items-center gap-2">
          <span className="flex-1">{t("theme-unsaved")}</span>
          <Button autoFocus onClick={() => setLeaving(undefined)}>
            {t("theme-unsaved-stay")}
          </Button>
          <Button
            variant="danger"
            onClick={() => {
              setLeaving(undefined);
              leaving();
            }}
          >
            {t("theme-unsaved-discard")}
          </Button>
        </div>
      ) : (
        <DialogActions>
          <Button onClick={() => leave(onClose)}>{t("diagnostics-close")}</Button>
          <Button
            variant="primary"
            disabled={readOnly || taken || !draft?.changed.length}
            onClick={() => void save()}
          >
            {t("theme-save")}
          </Button>
        </DialogActions>
      )}
    </Dialog>
  );
}

const slug = (name: string) =>
  name
    .toLowerCase()
    .normalize("NFD")
    .replace(/[\u0300-\u036f]/g, "")
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "") || "vscode";

/** Ordre d'affichage des groupes de jetons : `method.get` est dans `method`. */
const GROUPS = ["base", "method", "status", "git", "diff", "log", "graph", "timing"];

function tokenGroups(theme: Theme) {
  const groups = new Map<string, [string, string][]>(GROUPS.map((id) => [id, []]));
  for (const entry of Object.entries(theme.colors ?? {})) {
    const prefix = entry[0].includes(".") ? entry[0].split(".")[0]! : "base";
    (groups.get(prefix) ?? groups.get("base")!).push(entry);
  }
  return [
    ...[...groups].map(([id, entries]) => ({ id, section: "colors" as Section, entries })),
    { id: "syntax", section: "syntax" as Section, entries: Object.entries(theme.syntax ?? {}) },
  ].filter((group) => group.entries.length > 0);
}
