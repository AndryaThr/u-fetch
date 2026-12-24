import { useEffect, useState } from "react";
import { useApp } from "../context";
import { LANGUAGES } from "../i18n";
import { useSignal } from "../reactive";
import { ThemeEditor } from "../theme/ThemeEditor";
import { EMBEDDED_FONTS } from "../theme/fonts";
import { Button } from "../ui/button";
import { Pane, PaneHeader, PaneTitle } from "../ui/pane";
import { Input, Select, Textarea } from "../ui/field";
import { AgentServer } from "./AgentServer";
import { fields, labelId, type Field } from "./settings";

/**
 * Paramètres, générés depuis le JSON Schema : une section par catégorie, un
 * widget par type, provenance de chaque valeur et retour à la valeur héritée.
 * Les modifications vont dans la couche utilisateur.
 */
export function SettingsView({ collectionId }: { collectionId?: string }) {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  const effective = useSignal(settings.effective);
  const error = useSignal(settings.error);
  const [all, setAll] = useState<Field[]>();
  const [query, setQuery] = useState("");

  useEffect(() => {
    void transport.settingsSchema().then((schema) => setAll(fields(schema)));
  }, [transport]);

  const wanted = query.trim().toLowerCase();
  const visible = (all ?? []).filter((field) => {
    const id = labelId(field.path);
    return [field.path, t(id), t(`${id}-help`)].some((s) => s.toLowerCase().includes(wanted));
  });
  const categories = [...new Set(visible.map((field) => field.category))];

  return (
    <div className="flex min-h-0 flex-1 flex-col overflow-auto">
      <Pane className="shrink-0 gap-3 border-b border-border p-5">
        <h1 className="text-[1.5em] font-semibold">{t("settings-title")}</h1>
        <Input
          type="search"
          aria-label={t("settings-search")}
          placeholder={t("settings-search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        {error && (
          <p role="alert" className="text-danger">
            {i18n.error(error)}
          </p>
        )}
        {effective?.warnings.map((warning, index) => (
          <p key={index} className="text-warning">
            {i18n.error(warning)}
          </p>
        ))}
        {all && visible.length === 0 && <p className="text-fg-muted">{t("settings-empty")}</p>}
      </Pane>
      {categories.map((category) => (
        <Pane
          key={category}
          className="shrink-0 border-b border-border"
          aria-labelledby={`uf-settings-${category}`}
        >
          <PaneHeader className="px-5">
            <PaneTitle id={`uf-settings-${category}`}>
              {t(`settings-category-${category}`)}
            </PaneTitle>
          </PaneHeader>
          <div className="divide-y divide-border px-5">
            {visible
              .filter((field) => field.category === category)
              .map((field) => (
                <SettingRow key={field.path} field={field} />
              ))}
          </div>
        </Pane>
      ))}
      <AgentServer collectionId={collectionId} />
      <ThemeEditor />
    </div>
  );
}

function SettingRow({ field }: { field: Field }) {
  const { i18n, settings } = useApp();
  const { t } = i18n;
  const id = `uf-${labelId(field.path)}`;
  const label = labelId(field.path);
  const origin = settings.origin(field.path);
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-2 py-3">
      <div className="min-w-56 flex-1">
        <label htmlFor={id}>{t(label)}</label>
        <p id={`${id}-help`} className="text-fg-muted">
          {t(`${label}-help`)}
          {origin && ` ${t("settings-origin", { layer: t(`layer-${origin}`) })}`}
        </p>
      </div>
      {origin === "user" && (
        <Button variant="ghost" onClick={() => void settings.reset(field.path).catch(() => {})}>
          {t("settings-reset")}
        </Button>
      )}
      <Widget field={field} id={id} />
    </div>
  );
}

function Widget({ field, id }: { field: Field; id: string }) {
  const { i18n, settings, systemFonts, themes } = useApp();
  const { t } = i18n;
  const installed = useSignal(systemFonts);
  const themeList = useSignal(themes.list);
  const [listError, setListError] = useState(false);
  const { path, kind } = field;
  const value = settings.get<unknown>(path);
  const save = (next: unknown) => void settings.set(path, next).catch(() => {});
  const common = { id, "aria-describedby": `${id}-help`, className: "w-56" };

  const optionLabel = (option: string) => {
    if (path === "general.language" && (LANGUAGES as readonly string[]).includes(option)) {
      return t(`language-${option}`);
    }
    const key = `${labelId(path)}-option-${option}`;
    const text = t(key);
    return text === key ? option : text;
  };
  const select = (options: [value: string, label: string][]) => {
    const current = String(value ?? "");
    const known = options.some(([option]) => option === current);
    return (
      <Select {...common} value={current} onChange={(e) => save(e.target.value)}>
        {!known && <option value={current}>{current}</option>}
        {options.map(([option, label]) => (
          <option key={option} value={option}>
            {label}
          </option>
        ))}
      </Select>
    );
  };

  if (path.startsWith("general.colorScheme.")) {
    return select(themeList.map((theme) => [theme.id, theme.name]));
  }
  if (path.startsWith("fonts.") && path.endsWith(".family")) {
    const embedded: string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];
    return select([...new Set([...embedded, ...installed])].map((name) => [name, name]));
  }
  if (kind === "enum") return select((field.options ?? []).map((o) => [o, optionLabel(o)]));
  if (kind === "boolean") {
    return (
      <input
        id={id}
        aria-describedby={`${id}-help`}
        type="checkbox"
        className="size-4"
        checked={value === true}
        onChange={(e) => save(e.target.checked)}
      />
    );
  }
  if (kind === "list") {
    const text = JSON.stringify(value ?? [], null, 2);
    return (
      <div className="flex w-full flex-col gap-1">
        <Textarea
          key={text}
          id={id}
          aria-describedby={`${id}-help`}
          aria-invalid={listError}
          className="w-full font-editor"
          rows={Math.min(10, text.split("\n").length + 1)}
          defaultValue={text}
          onBlur={(e) => {
            if (e.target.value === text) return;
            try {
              const next: unknown = JSON.parse(e.target.value);
              setListError(!Array.isArray(next));
              if (Array.isArray(next)) save(next);
            } catch {
              setListError(true);
            }
          }}
        />
        {listError && (
          <p role="alert" className="text-danger">
            {t("settings-list-invalid")}
          </p>
        )}
      </div>
    );
  }
  const text = value === undefined || value === null ? "" : String(value);
  return (
    <Input
      {...common}
      key={text}
      type={kind === "string" ? "text" : "number"}
      step={kind === "number" ? "any" : undefined}
      defaultValue={text}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      onBlur={(e) => {
        const next = e.target.value;
        if (next === text) return;
        if (kind === "string") save(next);
        else if (next.trim() !== "" && Number.isFinite(Number(next))) save(Number(next));
        else e.target.value = text;
      }}
    />
  );
}
