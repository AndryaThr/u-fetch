import { useEffect, useState } from "react";
import { useApp } from "../context";
import { LANGUAGES } from "../i18n";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { AppPreview } from "../theme/AppPreview";
import { ThemeEditor } from "../theme/ThemeEditor";
import { SchemePicker } from "../theme/SchemePicker";
import { DEFAULT_SCHEME, findScheme, MAX_SHAPE, shapeOf } from "../theme/apply";
import { EMBEDDED_FONTS } from "../theme/fonts";
import { schemeGroups } from "../theme/themes";
import { Button } from "../ui/button";
import { Choices } from "../ui/choice";
import { cn } from "../ui/cn";
import { ColorPicker } from "../ui/color";
import { Input, Select } from "../ui/field";
import { Pane } from "../ui/pane";
import { PathField } from "../ui/path-field";
import { Split } from "../ui/split";
import { Switch } from "../ui/switch";
import { AgentServer } from "./AgentServer";
import { ListSetting } from "./ListSetting";
import { CATEGORY_FEATURE, PAGES, pageOf, type PageId } from "./pages";
import { fields, labelId, type Field } from "./settings";
import { ErrorText } from "../ui/notice";

/** Réglages dont la valeur tient toute la largeur, sous leur libellé. */
const WIDE = new Set(["general.colorScheme", "general.style", "general.collections.defaultFolder"]);
/** Au-delà, une liste déroulante. */
const FEW = 5;

const isChoice = ({ path, kind, options = [] }: Field) =>
  path === "general.colorScheme" ||
  (kind === "enum" && options.length <= FEW && path !== "general.language");

/**
 * Paramètres, générés depuis le JSON Schema : une page par usage, un widget par
 * type, provenance de chaque valeur et retour à la valeur héritée. La recherche
 * porte sur toutes les pages. Les modifications vont dans la couche utilisateur.
 */
export function SettingsView({ collectionId }: { collectionId?: string }) {
  const { i18n, transport, settings, features } = useApp();
  const { t } = i18n;
  const effective = useSignal(settings.effective);
  const error = useSignal(settings.error);
  const [all, setAll] = useState<Field[]>();
  const [query, setQuery] = useState("");
  const [page, setPage] = useState<PageId>("appearance");
  const [editing, setEditing] = useState(false);

  useEffect(() => {
    void transport.settingsSchema().then((schema) => setAll(fields(schema)));
  }, [transport]);

  const wanted = query.trim().toLowerCase();
  const visible = (all ?? []).filter((field) => {
    if (!wanted) return pageOf(field.path) === page;
    const id = labelId(field.path);
    return [field.path, t(id), t(`${id}-help`)].some((s) => s.toLowerCase().includes(wanted));
  });
  const shown = PAGES.filter((item) =>
    wanted ? visible.some((field) => pageOf(field.path) === item.id) : item.id === page,
  );
  const preview = !wanted && (page === "appearance" || page === "fonts");

  const section = (id: PageId, category: string, title: boolean) => {
    const feature = CATEGORY_FEATURE[category];
    const rows = visible.filter(
      (field) => pageOf(field.path) === id && field.category === category,
    );
    return (
      <section key={category} aria-labelledby={title ? `uf-settings-${category}` : undefined}>
        {title && (
          <h3 id={`uf-settings-${category}`} className="pt-4 pb-1 font-semibold text-fg-muted">
            {t(`settings-category-${category}`)}
          </h3>
        )}
        {feature && !features.has(feature) ? (
          <p className="flex flex-wrap items-center gap-3 py-3">
            <Icon name="status.info" className="text-fg-muted" />
            <span className="flex-1">{t("feature-missing")}</span>
            <Button onClick={() => features.show(feature)}>{t(`feature-${feature}`)}</Button>
          </p>
        ) : (
          <div className="divide-y divide-border">
            {rows.map((field) => (
              <SettingRow key={field.path} field={field} onEditSchemes={() => setEditing(true)} />
            ))}
          </div>
        )}
      </section>
    );
  };

  return (
    <Split id="settings" size={230}>
      <Pane className="flex-1 gap-3 border-r border-border p-3">
        <h1 className="px-2 pt-1 text-[1.4em] font-semibold">{t("settings-title")}</h1>
        <Input
          type="search"
          aria-label={t("settings-search")}
          placeholder={t("settings-search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <nav
          aria-label={t("settings-title")}
          className="flex min-h-0 flex-col gap-0.5 overflow-auto"
        >
          {PAGES.map((item) => {
            const current = shown.includes(item);
            return (
              <button
                key={item.id}
                type="button"
                aria-current={current && !wanted ? "page" : undefined}
                className={cn(
                  "flex h-control shrink-0 cursor-pointer items-center gap-2.5 rounded-md px-2 text-left hover:bg-bg-hover",
                  current && "bg-bg-selected",
                  wanted && !current && "text-fg-muted",
                )}
                onClick={() => {
                  setQuery("");
                  setPage(item.id);
                }}
              >
                <Icon name={item.icon} className="text-fg-muted" />
                <span className="truncate">{t(`settings-page-${item.id}`)}</span>
              </button>
            );
          })}
        </nav>
      </Pane>
      <Pane className="flex-1">
        {(error || (effective?.warnings.length ?? 0) > 0) && (
          <div className="flex shrink-0 flex-col gap-1 border-b border-border px-5 py-3">
            <ErrorText error={error} />
            {effective?.warnings.map((warning, index) => (
              <p key={index} className="text-warning">
                {i18n.error(warning)}
              </p>
            ))}
          </div>
        )}
        <div className="@container flex min-h-0 flex-1 flex-col">
          <div
            key={wanted ? "search" : page}
            className={cn(
              "flex min-h-0 flex-1",
              preview ? "flex-col-reverse @4xl:flex-row" : "flex-col",
            )}
          >
            <div
              tabIndex={0}
              role="region"
              aria-label={wanted ? t("settings-search") : t(`settings-page-${page}`)}
              className="min-h-0 min-w-0 flex-1 overflow-auto px-5 pb-6"
            >
              {all && visible.length === 0 && (
                <p className="py-5 text-fg-muted">{t("settings-empty")}</p>
              )}
              {shown.map((item) => {
                const categories = [
                  ...new Set(
                    visible.filter((f) => pageOf(f.path) === item.id).map((f) => f.category),
                  ),
                ];
                return (
                  <div key={item.id}>
                    <h2 id={`uf-page-${item.id}`} className="pt-5 text-[1.2em] font-semibold">
                      {t(`settings-page-${item.id}`)}
                    </h2>
                    {item.id === "network" && !features.has("capture") && (
                      <p className="pt-2 text-warning">{t("feature-network-text")}</p>
                    )}
                    {categories.map((category) =>
                      section(item.id, category, categories.length > 1),
                    )}
                    {item.id === "agents" && !wanted && features.has("mcp") && (
                      <AgentServer collectionId={collectionId} />
                    )}
                  </div>
                );
              })}
            </div>
            {preview && (
              <div className="shrink-0 border-b border-border p-4 @4xl:w-2/5 @4xl:max-w-xl @4xl:border-b-0 @4xl:border-l">
                <h2 className="pb-2 font-semibold">{t("theme-preview")}</h2>
                <AppPreview className="h-56 @4xl:h-96" />
              </div>
            )}
          </div>
        </div>
        {editing && <ThemeEditor onClose={() => setEditing(false)} />}
      </Pane>
    </Split>
  );
}

function SettingRow({ field, onEditSchemes }: { field: Field; onEditSchemes(): void }) {
  const { i18n, settings } = useApp();
  const { t } = i18n;
  const id = `uf-${labelId(field.path)}`;
  const label = labelId(field.path);
  const origin = settings.origin(field.path);
  const wide = WIDE.has(field.path) || field.kind === "list";
  // Une liste n'est pas un champ : son libellé la nomme sans la viser.
  return (
    <div className="flex flex-wrap items-center gap-x-6 gap-y-2 py-3">
      <div className="min-w-56 flex-1">
        {isChoice(field) || field.kind === "list" ? (
          <span>{t(label)}</span>
        ) : (
          <label htmlFor={id}>{t(label)}</label>
        )}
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
      {field.path === "general.colorScheme" && (
        <Button onClick={onEditSchemes}>
          <Icon name="action.edit" />
          {t("theme-editor-open")}
        </Button>
      )}
      <div className={wide ? "w-full" : "max-w-full"}>
        <Widget field={field} id={id} />
      </div>
    </div>
  );
}

function Widget({ field, id }: { field: Field; id: string }) {
  const { i18n, settings, systemFonts, themes } = useApp();
  const { t } = i18n;
  const installed = useSignal(systemFonts);
  const themeList = useSignal(themes.list);
  const custom = useSignal(themes.custom);
  const { path, kind } = field;
  const value = settings.get<unknown>(path);
  const save = (next: unknown) => void settings.set(path, next).catch(() => {});
  const describedBy = `${id}-help`;
  const label = t(labelId(path));
  const common = { id, "aria-describedby": describedBy, className: "w-56" };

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
        {options.map(([option, text]) => (
          <option key={option} value={option}>
            {text}
          </option>
        ))}
      </Select>
    );
  };

  if (path === "general.colorScheme") {
    const current = String(value ?? DEFAULT_SCHEME);
    const known = schemeGroups(themeList).some((group) => group.id === current);
    return (
      <SchemePicker
        label={label}
        describedBy={describedBy}
        value={known ? current : DEFAULT_SCHEME}
        onChange={save}
      />
    );
  }
  if (path === "general.accentColor") {
    return (
      <ColorPicker
        id={id}
        label={t("setting-general-accentColor-pick")}
        describedBy={describedBy}
        value={String(value ?? "")}
        fallback={
          findScheme(
            settings.get<string>("general.colorScheme") ?? DEFAULT_SCHEME,
            document.documentElement.dataset.mode === "dark" ? "dark" : "light",
            custom,
          ).scheme.accent
        }
        onChange={save}
      />
    );
  }
  if (path.startsWith("fonts.") && path.endsWith(".family")) {
    const embedded: string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];
    return select([...new Set([...embedded, ...installed])].map((name) => [name, name]));
  }
  if (path === "general.radius" || path === "general.gap") {
    const automatic = shapeOf(settings.get<string>("general.style"))[
      path === "general.radius" ? "radius" : "gap"
    ];
    return (
      <PixelSlider
        id={id}
        describedBy={describedBy}
        value={value as number | undefined}
        automatic={automatic}
        onChange={save}
      />
    );
  }
  const options = field.options ?? [];
  if (kind === "enum" && !isChoice(field))
    return select(options.map((option) => [option, optionLabel(option)]));
  if (kind === "enum") {
    return (
      <Choices
        label={label}
        describedBy={describedBy}
        name={id}
        value={String(value ?? "")}
        className={path === "general.style" ? "gap-2.5" : undefined}
        itemClassName={
          path === "general.style" ? "flex-col items-stretch gap-1.5 p-1.5" : undefined
        }
        options={options.map((option) => ({
          value: option,
          label: optionLabel(option),
          content: path === "general.style" && <StyleSketch style={option} />,
        }))}
        onChange={save}
      />
    );
  }
  if (kind === "boolean") {
    return (
      <Switch
        id={id}
        aria-describedby={describedBy}
        checked={value === true}
        onCheckedChange={save}
      />
    );
  }
  if (kind === "list") return <ListSetting path={path} id={id} describedBy={describedBy} />;
  if (path === "general.collections.defaultFolder")
    return (
      <FolderSetting
        key={String(value ?? "")}
        id={id}
        describedBy={describedBy}
        value={String(value ?? "")}
        onSave={save}
      />
    );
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

/** Dossier écrit en entier ; `~` n'est qu'une façon de l'écrire dans le fichier. */
function FolderSetting({
  id,
  describedBy,
  value,
  onSave,
}: {
  id: string;
  describedBy: string;
  value: string;
  onSave(value: string): void;
}) {
  const { transport } = useApp();
  const [text, setText] = useState(value);
  const [initial, setInitial] = useState(value);
  useEffect(() => {
    if (!value.startsWith("~")) return;
    let live = true;
    transport.pathCheck(value, null, true).then(
      ({ resolved }) => {
        if (!live) return;
        setInitial(resolved);
        setText((now) => (now === value ? resolved : now));
      },
      () => {},
    );
    return () => {
      live = false;
    };
  }, [transport, value]);
  const commit = (next: string) => {
    if (next.trim() && next !== initial) onSave(next.trim());
  };
  return (
    <PathField
      kind="folder"
      id={id}
      aria-describedby={describedBy}
      className="w-xl max-w-full"
      value={text}
      onChange={(next, picked) => {
        setText(next);
        if (picked) commit(next);
      }}
      onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
      onBlur={() => commit(text)}
    />
  );
}

/** Curseur de 0 à 16 px ; sans valeur, il montre celle du style choisi. */
function PixelSlider({
  id,
  describedBy,
  value,
  automatic,
  onChange,
}: {
  id: string;
  describedBy: string;
  value?: number;
  automatic: number;
  onChange(value: number): void;
}) {
  const { t } = useApp().i18n;
  // Pendant le glissement ; l'effet se voit aussitôt, `value` suit l'écriture.
  const [dragged, setDragged] = useState<number>();
  const shown = dragged ?? value ?? automatic;
  const text = t(
    dragged === undefined && value === undefined ? "settings-automatic" : "settings-pixels",
    {
      value: shown,
    },
  );
  return (
    <span className="flex items-center gap-3">
      <input
        type="range"
        id={id}
        aria-describedby={describedBy}
        aria-valuetext={text}
        className="w-44 cursor-pointer accent-accent"
        min={0}
        max={MAX_SHAPE}
        value={shown}
        onChange={(e) => {
          const next = Number(e.target.value);
          setDragged(next);
          onChange(next);
        }}
        onBlur={() => setDragged(undefined)}
        onPointerUp={() => setDragged(undefined)}
      />
      <span className="w-32 text-fg-muted">{text}</span>
    </span>
  );
}

/** Zones d'un style de design, en miniature ; suit `theme/tokens.css`. */
const SKETCHES: Record<string, string> = {
  flat: "border",
  card: "m-0.5 rounded-sm border shadow-sm",
  soft: "m-0.5 rounded-md",
  outline: "m-0.5 rounded-xs border bg-transparent!",
  sharp: "m-px border-2",
};

function StyleSketch({ style }: { style: string }) {
  const zone = cn("border-fg-muted/60 bg-bg", SKETCHES[style]);
  return (
    <span aria-hidden className="flex h-14 w-24 overflow-hidden rounded-sm bg-bg-selected">
      <span className={cn("w-1/3", zone)} />
      <span className="flex flex-1 flex-col">
        <span className={cn("h-1/3", zone)} />
        <span className={cn("flex-1", zone)} />
      </span>
    </span>
  );
}
