import { useState } from "react";
import { useApp } from "../context";
import { Field, Input, Select, Textarea } from "../ui/field";
import { readPath, writePath, type FieldSpec, type RealtimeDraft } from "./model";

/** Texte affiché d'une valeur du fichier. */
function shown(value: unknown, kind: FieldSpec["kind"]): string {
  if (value === undefined || value === null) return "";
  if (kind === "list") return (value as unknown[]).join(", ");
  if (kind === "json") return JSON.stringify(value, null, 2);
  return String(value as string | number | boolean);
}

/** Valeur du fichier pour le texte saisi ; `null` si le JSON est incomplet. */
function parsed(text: string, kind: FieldSpec["kind"], old: unknown): unknown {
  if (text.trim() === "") return undefined;
  if (kind === "number") return Number(text);
  if (kind === "boolean") return text === "true";
  if (kind === "list") {
    const items = text
      .split(",")
      .map((item) => item.trim())
      .filter(Boolean);
    return items.length ? items : undefined;
  }
  if (kind === "json") {
    try {
      return JSON.parse(text) as unknown;
    } catch {
      return null;
    }
  }
  return typeof old === "number" || (Array.isArray(kind) && /^\d+$/.test(text))
    ? Number(text)
    : text;
}

function OptionField({
  spec,
  value,
  onChange,
}: {
  spec: FieldSpec;
  value: unknown;
  onChange(value: unknown): void;
}) {
  const { t } = useApp().i18n;
  const { kind } = spec;
  // Le texte en cours de frappe (`a, ` ou un JSON incomplet) n'est pas encore une valeur.
  const [text, setText] = useState(() => shown(value, kind));
  const [invalid, setInvalid] = useState(false);
  const change = (next: string) => {
    setText(next);
    const result = parsed(next, kind, value);
    setInvalid(result === null);
    if (result !== null) onChange(result);
  };
  const label = t(spec.label ?? `realtime-option-${spec.path.replaceAll(".", "-")}`);
  if (kind === "boolean" || Array.isArray(kind)) {
    const options = kind === "boolean" ? ["true", "false"] : (kind as readonly string[]);
    return (
      <Field label={label}>
        <Select value={text} onChange={(e) => change(e.target.value)}>
          <option value="">{t("realtime-option-default")}</option>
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
  }
  return (
    <Field label={label}>
      {kind === "json" ? (
        <Textarea
          rows={5}
          className="font-mono"
          aria-invalid={invalid}
          value={text}
          onChange={(e) => change(e.target.value)}
        />
      ) : (
        <Input
          type={kind === "number" ? "number" : "text"}
          min={kind === "number" ? 0 : undefined}
          placeholder={t("realtime-option-default")}
          value={text}
          onChange={(e) => change(e.target.value)}
        />
      )}
    </Field>
  );
}

/** Formulaire des clés propres à un protocole ; un champ vide garde la valeur par défaut. */
export function OptionsForm({
  fields,
  draft,
  edit,
}: {
  fields: readonly FieldSpec[];
  draft: RealtimeDraft;
  edit(change: (draft: RealtimeDraft) => RealtimeDraft): void;
}) {
  return (
    <div className="flex max-w-2xl flex-col gap-2 p-3">
      {fields.map((spec) => (
        <OptionField
          key={spec.path}
          spec={spec}
          value={readPath(draft, spec.path)}
          onChange={(value) => edit((d) => writePath(d, spec.path, value))}
        />
      ))}
    </div>
  );
}
