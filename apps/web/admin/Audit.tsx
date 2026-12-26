import { useAdmin, useData, useFormats } from "./context";
import { Card, Refusal, Table } from "./parts";

/** Connexions et actions de l'administration, sans adresse. */
export function Audit() {
  const { api, i18n } = useAdmin();
  const { t } = i18n;
  const { time } = useFormats();
  const { data, error } = useData("audit", () => api.audit());
  return (
    <Card title={t("admin-audit")}>
      <Refusal error={error} />
      {data && (
        <Table
          label={t("admin-audit")}
          columns={[t("admin-date"), t("admin-action"), t("admin-detail")]}
        >
          {data.map((entry, index) => (
            <tr key={index} className="border-b border-border">
              <td className="px-2 py-1 whitespace-nowrap">{time(entry.at)}</td>
              <td className="px-2 py-1">{t(`admin-action-${entry.action}`)}</td>
              <td className="px-2 py-1">{entry.detail}</td>
            </tr>
          ))}
        </Table>
      )}
    </Card>
  );
}
