import type { SoapFault, XmlNode } from "../bindings";
import { useApp } from "../context";

/** Fault SOAP d'une réponse. */
export function FaultView({ fault }: { fault: SoapFault }) {
  const { t } = useApp().i18n;
  const rows = (["code", "subcode", "reason", "actor", "detail"] as const).filter(
    (name) => fault[name],
  );
  return (
    <dl data-zone="output" className="grid grid-cols-[minmax(100px,auto)_1fr] gap-x-4 select-text">
      {rows.map((name) => (
        <div key={name} className="contents">
          <dt className="py-1 text-fg-muted">{t(`viewer-fault-${name}`)}</dt>
          <dd className="py-1 break-words">
            {name === "detail" ? (
              <pre className="font-editor whitespace-pre-wrap">{fault.detail}</pre>
            ) : (
              fault[name]
            )}
          </dd>
        </div>
      ))}
    </dl>
  );
}

/** Éléments et attributs d'une réponse XML ; en choisir un donne son XPath. */
export function XmlTree({
  nodes,
  truncated,
  onPick,
}: {
  nodes: readonly XmlNode[];
  truncated: boolean;
  onPick(path: string): void;
}) {
  const { t } = useApp().i18n;
  return (
    <>
      <p className="pb-2 text-fg-muted">{t("viewer-xml-hint")}</p>
      <ul aria-label={t("viewer-tab-tree")} data-zone="output" className="font-editor">
        {nodes.map(({ depth, name, path, text }) => (
          <li key={path} style={{ paddingLeft: depth * 16 }} className="flex gap-2">
            <button
              type="button"
              title={path}
              className="shrink-0 cursor-pointer text-accent hover:underline"
              onClick={() => onPick(path)}
            >
              {name}
            </button>
            {text && <span className="truncate text-fg-muted select-text">{text}</span>}
          </li>
        ))}
      </ul>
      {truncated && (
        <p className="pt-2 text-warning">{t("viewer-xml-truncated", { count: nodes.length })}</p>
      )}
    </>
  );
}
