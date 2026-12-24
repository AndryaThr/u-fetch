import { useEffect, useState } from "react";
import type { PluginInfo } from "../bindings";
import { useApp } from "../context";
import type { AuthDraft } from "../request/AuthTab";
import { Field, Select, Textarea } from "../ui/field";

const NO_CONFIG = "{}";

/** Réglages libres du plugin, en JSON ; rien n'est écrit tant qu'ils sont illisibles. */
function Config({ auth, onChange }: { auth: AuthDraft; onChange(auth: AuthDraft): void }) {
  const { t } = useApp().i18n;
  const [text, setText] = useState(() =>
    auth.config ? JSON.stringify(auth.config, null, 2) : NO_CONFIG,
  );
  const [invalid, setInvalid] = useState(false);
  return (
    <Field label={t("auth-config")}>
      <Textarea
        rows={6}
        className="font-mono"
        aria-invalid={invalid}
        value={text}
        onChange={(e) => {
          setText(e.target.value);
          let config: unknown;
          try {
            config = JSON.parse(e.target.value.trim() || NO_CONFIG);
          } catch {
            config = undefined;
          }
          const usable = typeof config === "object" && config !== null && !Array.isArray(config);
          setInvalid(!usable);
          if (usable) onChange({ ...auth, config });
        }}
      />
      <span role={invalid ? "alert" : undefined} className="text-fg-muted">
        {t(invalid ? "auth-config-invalid" : "auth-config-hint")}
      </span>
    </Field>
  );
}

/** Authentification donnée à un plugin (plan 64) : lequel, et ses réglages. */
export function PluginAuth({
  collectionId,
  auth,
  onChange,
}: {
  collectionId: string;
  auth: AuthDraft;
  onChange(auth: AuthDraft): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [plugins, setPlugins] = useState<PluginInfo[]>([]);
  useEffect(() => {
    let live = true;
    transport.pluginsList(collectionId).then(
      (list) => live && setPlugins(list.filter((plugin) => plugin.kind === "auth")),
      () => live && setPlugins([]),
    );
    return () => {
      live = false;
    };
  }, [transport, collectionId]);
  const id = typeof auth.plugin === "string" ? auth.plugin : "";
  const chosen = plugins.find((plugin) => plugin.id === id);
  return (
    <>
      <Field label={t("auth-plugin")}>
        <Select value={id} onChange={(e) => onChange({ ...auth, plugin: e.target.value })}>
          {!chosen && <option value={id}>{id || t("auth-plugin-choose")}</option>}
          {plugins.map((plugin) => (
            <option key={plugin.id} value={plugin.id}>
              {plugin.name}
            </option>
          ))}
        </Select>
      </Field>
      {!(chosen?.enabled || chosen?.inCollection) && (
        <p className="text-fg-muted">{t("auth-plugin-off")}</p>
      )}
      <Config key={id} auth={auth} onChange={onChange} />
    </>
  );
}
