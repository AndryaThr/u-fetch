import { For, Show } from "solid-js";
import { useApp } from "../context";
import type { RequestSettingsDraft } from "./model";

type FieldKind = "number" | "text" | "boolean" | "select";

interface FieldDef {
  key: keyof RequestSettingsDraft & string;
  kind: FieldKind;
  options?: readonly string[];
}

const FIELDS: readonly FieldDef[] = [
  { key: "timeoutMs", kind: "number" },
  { key: "connectTimeoutMs", kind: "number" },
  { key: "followRedirects", kind: "boolean" },
  { key: "maxRedirects", kind: "number" },
  { key: "keepMethodOnRedirect", kind: "boolean" },
  { key: "authOnRedirect", kind: "boolean" },
  { key: "verifyTls", kind: "boolean" },
  { key: "tlsMinVersion", kind: "select", options: ["1.0", "1.1", "1.2", "1.3"] },
  { key: "tlsCiphers", kind: "text" },
  { key: "httpVersion", kind: "select", options: ["auto", "1.1", "2", "3"] },
  { key: "userAgent", kind: "text" },
  { key: "encodeUrl", kind: "boolean" },
  { key: "cookieJar", kind: "boolean" },
  { key: "removeReferer", kind: "boolean" },
  { key: "decompress", kind: "boolean" },
  { key: "proxy", kind: "text" },
];

/** Réglages de la requête : chaque champ vide hérite des dossiers et des défauts. */
export function SettingsTab(props: {
  settings: RequestSettingsDraft;
  onChange(settings: RequestSettingsDraft): void;
}) {
  const { t } = useApp().i18n;

  const set = (field: FieldDef, raw: string) => {
    const next: RequestSettingsDraft = { ...props.settings };
    if (raw === "") delete next[field.key];
    else if (field.kind === "number") next[field.key] = Number(raw);
    else if (field.kind === "boolean") next[field.key] = raw === "true";
    else next[field.key] = raw;
    props.onChange(next);
  };
  const current = (field: FieldDef): string => {
    const value = props.settings[field.key];
    return value === undefined || value === null ? "" : String(value);
  };

  return (
    <div class="uf-request-settings">
      <p class="uf-muted">{t("request-settings-hint")}</p>
      <For each={FIELDS}>
        {(field) => (
          <label class="uf-request-setting">
            <span>{t(`setting-requestDefaults-${field.key}`)}</span>
            <Show
              when={field.kind === "select"}
              fallback={
                <Show
                  when={field.kind !== "boolean"}
                  fallback={
                    <select
                      value={current(field)}
                      onChange={(e) => set(field, e.currentTarget.value)}
                    >
                      <option value="">{t("request-settings-inherit")}</option>
                      <option value="true">{t("request-settings-yes")}</option>
                      <option value="false">{t("request-settings-no")}</option>
                    </select>
                  }
                >
                  <input
                    type={field.kind === "number" ? "number" : "text"}
                    min={field.kind === "number" ? 0 : undefined}
                    value={current(field)}
                    placeholder={t("request-settings-inherit")}
                    onInput={(e) => set(field, e.currentTarget.value)}
                  />
                </Show>
              }
            >
              <select value={current(field)} onChange={(e) => set(field, e.currentTarget.value)}>
                <option value="">{t("request-settings-inherit")}</option>
                <For each={field.options ?? []}>
                  {(option) => <option value={option}>{option}</option>}
                </For>
              </select>
            </Show>
          </label>
        )}
      </For>
    </div>
  );
}
