import type { FieldSpec, RealtimeDraft } from "../realtime/model";
import { OptionsForm } from "../realtime/OptionsForm";
import { FileRows } from "../request/FileRows";
import type { SoapDraft } from "../request/model";

const FIELDS: readonly FieldSpec[] = (
  [
    ["security.username", "text"],
    ["security.password", "text"],
    ["security.passwordType", ["text", "digest"]],
    ["security.timestamp", "boolean"],
    ["security.signature.privateKey", "text"],
    ["security.signature.certificate", "text"],
    ["security.signature.algorithm", ["rsa-sha256", "rsa-pss-sha256"]],
    ["security.signature.timestamp", "boolean"],
    ["security.encryption.certificate", "text"],
    ["security.saml.issuer", "text"],
    ["security.saml.audience", "text"],
    ["security.saml.subject", "text"],
    ["security.saml.recipient", "text"],
    ["security.saml.nameIdFormat", "text"],
    ["security.saml.validitySeconds", "number"],
    ["security.saml.sign", "boolean"],
    ["security.saml.attributes", "json"],
    ["addressing.action", "text"],
    ["addressing.messageId", "text"],
    ["addressing.to", "text"],
    ["addressing.replyTo", "text"],
    ["acceptFault", "boolean"],
    ["validateResponse", "boolean"],
    ["mtom", "boolean"],
  ] as const
).map(([path, kind]) => ({
  path: `soap.${path}`,
  kind,
  label: `soap-option-${path.replaceAll(".", "-")}`,
}));

/** Réglages d'envoi d'une requête SOAP, et ses pièces jointes. */
export function SoapOptions({
  draft,
  onChange,
}: {
  draft: SoapDraft;
  onChange(patch: Partial<SoapDraft>): void;
}) {
  return (
    <>
      <OptionsForm
        fields={FIELDS}
        draft={draft as unknown as RealtimeDraft}
        // Une clé vidée disparaît : elle est rendue absente plutôt que gardée.
        edit={(change) => {
          const { soap } = change(draft as unknown as RealtimeDraft) as unknown as SoapDraft;
          onChange({ soap });
        }}
      />
      <FileRows
        prefix="soap-files"
        name="id"
        fallback="file"
        rows={draft.soap?.attachments ?? []}
        onChange={(attachments) => onChange({ soap: { ...draft.soap, attachments } })}
      />
    </>
  );
}
