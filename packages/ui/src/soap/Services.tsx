import type { SoapDescription, SoapOperation, SoapPort, SoapService } from "../bindings";
import { useApp } from "../context";
import type { SoapDraft } from "../request/model";
import { cn } from "../ui/cn";

/** Services, ports et opérations d'un WSDL, avec leur documentation. */
export function Services({
  description,
  chosen,
  onChoose,
}: {
  description: SoapDescription;
  chosen: SoapDraft["soap"];
  onChoose(service: SoapService, port: SoapPort, operation: SoapOperation): void;
}) {
  const { t } = useApp().i18n;
  return (
    <div className="flex flex-col gap-3 p-3">
      {description.doc && <p className="select-text">{description.doc}</p>}
      {description.missing.length > 0 && (
        <p className="text-warning">
          {t("soap-missing", { names: description.missing.join(", ") })}
        </p>
      )}
      {description.services.length === 0 && (
        <p className="text-fg-muted">{t("soap-services-empty")}</p>
      )}
      {description.services.map((service) => (
        <section key={service.name}>
          <h2 className="font-semibold">{service.name}</h2>
          {service.doc && <p className="text-fg-muted">{service.doc}</p>}
          {service.ports.map((port) => (
            <section key={port.name} className="pt-1 pl-3">
              <h3>
                {port.name}{" "}
                <span className="text-fg-muted">{`SOAP ${port.version} · ${port.address}`}</span>
              </h3>
              <ul className="pl-3">
                {port.operations.map((operation) => {
                  const current =
                    chosen?.operation === operation.name &&
                    (chosen?.port ?? port.name) === port.name &&
                    (chosen?.service ?? service.name) === service.name;
                  return (
                    <li key={operation.name}>
                      <button
                        type="button"
                        aria-pressed={current}
                        className={cn(
                          "cursor-pointer text-accent hover:underline",
                          current && "font-semibold",
                        )}
                        onClick={() => onChoose(service, port, operation)}
                      >
                        {operation.name}
                      </button>
                      {operation.doc && (
                        <span className="text-fg-muted">{` — ${operation.doc}`}</span>
                      )}
                    </li>
                  );
                })}
              </ul>
            </section>
          ))}
        </section>
      ))}
    </div>
  );
}
