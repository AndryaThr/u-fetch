import type { ImportNote } from "../bindings";
import { useApp } from "../context";

/** Remarques traduites ; un code inconnu est affiché tel quel. */
const NOTES = new Set([
  "auth-unsupported",
  "auth-apikey-cookie",
  "automation-delay",
  "automation-unsupported",
  "body-unsupported",
  "body-variants",
  "cookie-params",
  "deprecated",
  "duplicate-operation",
  "insomnia-cookies",
  "insomnia-resource",
  "insomnia-tag",
  "item-unsupported",
  "kept",
  "lost-auth",
  "lost-auth-field",
  "lost-automation",
  "lost-body",
  "lost-disabled",
  "lost-docs",
  "lost-examples",
  "lost-expect",
  "lost-files",
  "lost-folder",
  "lost-scripts",
  "lost-settings",
  "lost-soap",
  "method-unsupported",
  "openapi-webhooks",
  "paw-dynamic",
  "paw-options",
  "paw-request-variable",
  "paw-unsupported",
  "proto-no-service",
  "raml-include",
  "raml-missing",
  "raml-response",
  "raml-template",
  "raml-uses",
  "script-unread",
  "script-untranslated",
  "scripts-kept",
  "secret-suggested",
  "secret-value-skipped",
  "soapui-assertion",
  "soapui-call-assertion",
  "soapui-disabled",
  "soapui-expansion",
  "soapui-no-wsdl",
  "soapui-part",
  "soapui-step",
  "soapui-transfer",
  "thunder-hooks",
  "thunder-tests",
  "wsdl-no-soap",
  "wsdl-schema-missing",
]);

/** Ce qu'une conversion a changé ou laissé de côté, à l'import comme à l'export. */
export function ConvertNotes({
  approximations,
  ignored,
}: {
  approximations: ImportNote[];
  ignored: ImportNote[];
}) {
  const { t } = useApp().i18n;
  const note = ({ code, args, location }: ImportNote) => {
    const text = NOTES.has(code) ? t(`convert-${code}`, args) : t("convert-unknown-note", { code });
    return location ? `${location} — ${text}` : text;
  };
  return (
    [
      ["import-approximations", approximations],
      ["import-ignored", ignored],
    ] as const
  ).map(
    ([id, notes]) =>
      notes.length > 0 && (
        <details key={id} open={id === "import-ignored"}>
          <summary className="cursor-pointer text-warning">
            {t(id, { count: notes.length })}
          </summary>
          <ul className="list-disc pl-5">
            {notes.map((item, index) => (
              <li key={index}>{note(item)}</li>
            ))}
          </ul>
        </details>
      ),
  );
}
