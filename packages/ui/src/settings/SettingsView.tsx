import { createMemo, createResource, createSignal, For, Show, type JSX } from "solid-js";
import { useApp } from "../context";
import { LANGUAGES } from "../i18n";
import { SCHEMES, schemeName } from "../theme/apply";
import { EMBEDDED_FONTS } from "../theme/fonts";
import { fields, labelId, type Field } from "./settings";

/**
 * Écran des paramètres, généré depuis le JSON Schema : un widget par type,
 * recherche, groupes par catégorie, provenance de chaque valeur et retour à la
 * valeur héritée. Les modifications vont dans la couche utilisateur.
 */
export function SettingsView() {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  const [schema] = createResource(() => transport.settingsSchema());
  const [query, setQuery] = createSignal("");
  const all = createMemo(() => (schema() ? fields(schema()!) : []));

  const matches = (field: Field) => {
    const q = query().trim().toLowerCase();
    if (!q) return true;
    const id = labelId(field.path);
    return [field.path, t(id), t(`${id}-help`)].some((s) => s.toLowerCase().includes(q));
  };
  const visible = createMemo(() => all().filter(matches));
  const categories = createMemo(() => [...new Set(visible().map((f) => f.category))]);

  return (
    <div class="uf-view uf-settings">
      <h1>{t("settings-title")}</h1>
      <input
        type="search"
        class="uf-settings-search"
        aria-label={t("settings-search")}
        placeholder={t("settings-search")}
        value={query()}
        onInput={(e) => setQuery(e.currentTarget.value)}
      />
      <Show when={settings.error()}>
        {(error) => (
          <p class="uf-error" role="alert">
            {i18n.error(error())}
          </p>
        )}
      </Show>
      <For each={settings.effective()?.warnings ?? []}>
        {(warning) => <p class="uf-warning">{i18n.error(warning)}</p>}
      </For>
      <Show when={schema() && visible().length === 0}>
        <p class="uf-muted">{t("settings-empty")}</p>
      </Show>
      <For each={categories()}>
        {(category) => (
          <section class="uf-settings-group" aria-labelledby={`uf-settings-${category}`}>
            <h2 id={`uf-settings-${category}`}>{t(`settings-category-${category}`)}</h2>
            <For each={visible().filter((f) => f.category === category)}>
              {(field) => <SettingRow field={field} />}
            </For>
          </section>
        )}
      </For>
    </div>
  );
}

function SettingRow(props: { field: Field }) {
  const { i18n, settings } = useApp();
  const { t } = i18n;
  const path = props.field.path;
  const id = `uf-setting-${path.replaceAll(".", "-")}`;
  const label = labelId(path);
  const origin = () => settings.origin(path);
  const save = (value: unknown) => void settings.set(path, value).catch(() => {});

  return (
    <div class="uf-setting">
      <div class="uf-setting-text">
        <label for={id}>{t(label)}</label>
        <p id={`${id}-help`} class="uf-muted">
          {t(`${label}-help`)}
        </p>
        <Show when={origin()}>
          {(layer) => (
            <p class="uf-setting-origin">
              {t("settings-origin", { layer: t(`layer-${layer()}`) })}
            </p>
          )}
        </Show>
      </div>
      <div class="uf-setting-control">
        <Widget field={props.field} id={id} save={save} />
        <Show when={origin() === "user"}>
          <button type="button" onClick={() => void settings.reset(path).catch(() => {})}>
            {t("settings-reset")}
          </button>
        </Show>
      </div>
    </div>
  );
}

function Widget(props: { field: Field; id: string; save(value: unknown): void }): JSX.Element {
  const { i18n, settings, systemFonts } = useApp();
  const { t } = i18n;
  const path = props.field.path;
  const value = () => settings.get<unknown>(path);
  const describedBy = `${props.id}-help`;
  const [listError, setListError] = createSignal(false);

  const optionLabel = (option: string) => {
    if (path === "general.language" && (LANGUAGES as readonly string[]).includes(option)) {
      return t(`language-${option}`);
    }
    const key = `${labelId(path)}-option-${option}`;
    const text = t(key);
    return text === key ? option : text;
  };

  if (path.startsWith("general.colorScheme.")) {
    return (
      <select
        id={props.id}
        aria-describedby={describedBy}
        value={String(value() ?? "")}
        onChange={(e) => props.save(e.currentTarget.value)}
      >
        <For each={SCHEMES}>{(id) => <option value={id}>{schemeName(id)}</option>}</For>
      </select>
    );
  }

  if (path.startsWith("fonts.") && path.endsWith(".family")) {
    const embedded: readonly string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];
    const installed = () => systemFonts().filter((f) => !embedded.includes(f));
    return (
      <select
        id={props.id}
        aria-describedby={describedBy}
        value={String(value() ?? "")}
        onChange={(e) => props.save(e.currentTarget.value)}
      >
        <optgroup label={t("fonts-embedded")}>
          <For each={embedded}>{(family) => <option value={family}>{family}</option>}</For>
        </optgroup>
        <Show when={installed().length > 0}>
          <optgroup label={t("fonts-system")}>
            <For each={installed()}>{(family) => <option value={family}>{family}</option>}</For>
          </optgroup>
        </Show>
      </select>
    );
  }

  switch (props.field.kind) {
    case "boolean":
      return (
        <input
          id={props.id}
          type="checkbox"
          aria-describedby={describedBy}
          checked={value() === true}
          onChange={(e) => props.save(e.currentTarget.checked)}
        />
      );
    case "enum":
      return (
        <select
          id={props.id}
          aria-describedby={describedBy}
          value={String(value() ?? "")}
          onChange={(e) => props.save(e.currentTarget.value)}
        >
          <For each={props.field.options}>
            {(option) => <option value={option}>{optionLabel(option)}</option>}
          </For>
        </select>
      );
    case "integer":
    case "number":
      return (
        <input
          id={props.id}
          type="number"
          step={props.field.kind === "integer" ? 1 : 0.1}
          min="0"
          aria-describedby={describedBy}
          value={String(value() ?? "")}
          onChange={(e) => {
            const n = e.currentTarget.valueAsNumber;
            if (Number.isFinite(n)) props.save(props.field.kind === "integer" ? Math.round(n) : n);
          }}
        />
      );
    case "list":
      return (
        <div class="uf-setting-list">
          <textarea
            id={props.id}
            rows="3"
            aria-describedby={describedBy}
            aria-invalid={listError()}
            data-zone="editor"
            value={JSON.stringify(value() ?? [], null, 2)}
            onChange={(e) => {
              try {
                const parsed: unknown = JSON.parse(e.currentTarget.value);
                if (!Array.isArray(parsed)) throw new Error("liste attendue");
                setListError(false);
                props.save(parsed);
              } catch {
                setListError(true);
              }
            }}
          />
          <Show when={listError()}>
            <p class="uf-error">{t("settings-list-invalid")}</p>
          </Show>
        </div>
      );
    default:
      return (
        <input
          id={props.id}
          type="text"
          aria-describedby={describedBy}
          value={String(value() ?? "")}
          onChange={(e) => {
            const text = e.currentTarget.value;
            // Vide : la valeur héritée revient (champ facultatif).
            if (text === "") void settings.reset(path).catch(() => {});
            else props.save(text);
          }}
        />
      );
  }
}
