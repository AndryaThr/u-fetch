import { useApp } from "../context";
import { Field, Input, Select } from "../ui/field";
import type { RequestSettingsDraft } from "./model";

/** `number`, `text`, `boolean`, ou la liste des valeurs admises. */
const FIELDS: readonly [string, "number" | "text" | "boolean" | readonly string[]][] = [
  ["timeoutMs", "number"],
  ["connectTimeoutMs", "number"],
  ["followRedirects", "boolean"],
  ["maxRedirects", "number"],
  ["keepMethodOnRedirect", "boolean"],
  ["authOnRedirect", "boolean"],
  ["verifyTls", "boolean"],
  ["tlsMinVersion", ["1.0", "1.1", "1.2", "1.3"]],
  ["tlsCiphers", "text"],
  ["httpVersion", ["auto", "1.1", "2", "3"]],
  ["useAltSvc", "boolean"],
  ["userAgent", "text"],
  ["encodeUrl", "boolean"],
  ["cookieJar", "boolean"],
  ["removeReferer", "boolean"],
  ["decompress", "boolean"],
  ["proxy", "text"],
];

/** Réglages de la requête : chaque champ vide hérite des dossiers et des défauts. */
export function SettingsTab({
  settings = {},
  onChange,
}: {
  settings?: RequestSettingsDraft;
  onChange(settings: RequestSettingsDraft | undefined): void;
}) {
  const { t } = useApp().i18n;
  const set = (key: string, value: unknown) => {
    const next: RequestSettingsDraft = { ...settings, [key]: value };
    if (value === undefined) delete next[key];
    onChange(Object.keys(next).length ? next : undefined);
  };

  return (
    <div className="flex max-w-2xl flex-col gap-2 p-3">
      <p className="text-fg-muted">{t("request-settings-hint")}</p>
      {FIELDS.map(([key, kind]) => {
        const raw = settings[key];
        const value = raw === undefined || raw === null ? "" : String(raw);
        const label = t(`setting-requestDefaults-${key}`);
        if (kind === "number" || kind === "text") {
          return (
            <Field key={key} label={label}>
              <Input
                type={kind}
                min={kind === "number" ? 0 : undefined}
                placeholder={t("request-settings-inherit")}
                value={value}
                onChange={({ target }) => {
                  if (!target.value) set(key, undefined);
                  else set(key, kind === "number" ? Number(target.value) : target.value);
                }}
              />
            </Field>
          );
        }
        const options = kind === "boolean" ? ["true", "false"] : kind;
        return (
          <Field key={key} label={label}>
            <Select
              value={value}
              onChange={({ target }) => {
                if (!target.value) set(key, undefined);
                else set(key, kind === "boolean" ? target.value === "true" : target.value);
              }}
            >
              <option value="">{t("request-settings-inherit")}</option>
              {options.map((option) => (
                <option key={option} value={option}>
                  {kind === "boolean"
                    ? t(option === "true" ? "request-settings-yes" : "request-settings-no")
                    : option}
                </option>
              ))}
            </Select>
          </Field>
        );
      })}
    </div>
  );
}
