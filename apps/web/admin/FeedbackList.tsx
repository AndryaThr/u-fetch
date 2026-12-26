import { Icon } from "@u-fetch/ui/icons";
import { Button } from "@u-fetch/ui/ui/button";
import { Input, Select } from "@u-fetch/ui/ui/field";
import { useState } from "react";
import { KINDS, STATUSES } from "./api";
import { dayOf, useAdmin, useData, useFormats } from "./context";
import { Labelled, Pager, PasswordDialog, Refusal, Table } from "./parts";
import { StatusForm } from "./StatusForm";

const FILTERS = ["kind", "status", "version", "system", "from", "to", "search"] as const;
const DAY = 86_400;

/** Filtres de l'adresse, tels que le serveur les attend. */
function filterOf(query: URLSearchParams) {
  const text = (name: string) => query.get(name) ?? "";
  const date = (name: string, shift: number) => {
    const day = dayOf(text(name));
    return Number.isNaN(day) ? {} : { [name]: (day + shift) * DAY };
  };
  return {
    kind: text("kind"),
    status: text("status"),
    version: text("version"),
    system: text("system"),
    search: text("search"),
    oldest: text("order") === "oldest",
    ...date("from", 0),
    // Le dernier jour est compris.
    ...date("to", 1),
  };
}

export function FeedbackList() {
  const { api, i18n, query, go } = useAdmin();
  const { t } = i18n;
  const { number, time } = useFormats();
  const [chosen, setChosen] = useState<ReadonlySet<string>>(new Set());
  const [asked, setAsked] = useState<"delete" | "csv" | "json">();
  const [search, setSearch] = useState(query.get("search") ?? "");
  const page = Math.max(0, Number(query.get("page")) || 0);
  const filter = filterOf(query);
  const wanted = new URLSearchParams(
    Object.entries({ ...filter, page }).map(([name, value]) => [name, String(value)]),
  );
  const { data, error, reload } = useData(wanted.toString(), () => api.list(wanted));
  const set = (name: string, value: string) => {
    setChosen(new Set());
    go({ [name]: value, page: "" }, { replace: true });
  };
  const oldest = filter.oldest;
  // Une ligne sortie de la liste n'est plus choisie.
  const tickets = data?.items.map(({ ticket }) => ticket).filter((one) => chosen.has(one)) ?? [];
  const all = data !== undefined && data.items.length > 0 && tickets.length === data.items.length;

  const select = (name: "kind" | "status" | "version" | "system", options: [string, string][]) => (
    <Labelled label={t(`admin-${name}`)}>
      {(id) => (
        <Select id={id} value={filter[name]} onChange={(e) => set(name, e.target.value)}>
          <option value="">{t("admin-all")}</option>
          {options.map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </Select>
      )}
    </Labelled>
  );
  const same = (values: readonly string[] = []) =>
    values.map((value): [string, string] => [value, value]);

  return (
    <div className="flex flex-col gap-4">
      <form
        role="search"
        className="flex flex-wrap items-end gap-3"
        onSubmit={(event) => {
          event.preventDefault();
          set("search", search);
        }}
      >
        <Labelled label={t("admin-search")} className="min-w-52 flex-1">
          {(id) => (
            <Input
              id={id}
              type="search"
              value={search}
              onChange={(event) => {
                setSearch(event.target.value);
                if (!event.target.value) set("search", "");
              }}
            />
          )}
        </Labelled>
        {select(
          "kind",
          KINDS.map((kind) => [kind, t(`feedback-kind-${kind}`)]),
        )}
        {select(
          "status",
          STATUSES.map((status) => [status, t(`admin-status-${status}`)]),
        )}
        {select("version", same(data?.versions))}
        {select("system", same(data?.systems))}
        {(["from", "to"] as const).map((name) => (
          <Labelled key={name} label={t(`admin-${name}`)}>
            {(id) => (
              <Input
                id={id}
                type="date"
                value={query.get(name) ?? ""}
                onChange={(event) => set(name, event.target.value)}
              />
            )}
          </Labelled>
        ))}
        <Button type="submit">
          <Icon name="action.search" />
          {t("admin-search")}
        </Button>
        {FILTERS.some((name) => query.get(name)) && (
          <Button
            variant="ghost"
            onClick={() => {
              setSearch("");
              setChosen(new Set());
              go({ view: "feedback" }, { fresh: true });
            }}
          >
            {t("admin-reset")}
          </Button>
        )}
      </form>

      <div className="flex flex-wrap items-center gap-3">
        <p role="status" className="mr-auto">
          {data && t("admin-found", { count: data.total })}
        </p>
        <Button onClick={() => setAsked("csv")}>
          <Icon name="action.export" />
          {t("admin-export", { format: "CSV" })}
        </Button>
        <Button onClick={() => setAsked("json")}>
          <Icon name="action.export" />
          {t("admin-export", { format: "JSON" })}
        </Button>
      </div>
      <Refusal error={error} />

      {tickets.length > 0 && (
        <div
          role="group"
          aria-label={t("admin-chosen", { count: tickets.length })}
          className="flex flex-wrap items-end gap-3 rounded-md border border-accent bg-bg p-3"
        >
          <span className="self-center font-semibold">
            {t("admin-chosen", { count: tickets.length })}
          </span>
          <StatusForm
            tickets={tickets}
            onDone={() => {
              setChosen(new Set());
              reload();
            }}
          />
          <Button variant="danger" onClick={() => setAsked("delete")}>
            <Icon name="action.delete" />
            {t("admin-delete")}
          </Button>
        </div>
      )}

      {data && data.items.length > 0 && (
        <div className="rounded-md border border-border bg-bg">
          <Table
            label={t("admin-feedback")}
            columns={[
              <input
                key="all"
                type="checkbox"
                aria-label={t("admin-choose-all")}
                checked={all}
                onChange={() =>
                  setChosen(new Set(all ? [] : data.items.map(({ ticket }) => ticket)))
                }
              />,
              <button
                key="date"
                type="button"
                className="inline-flex cursor-pointer items-center gap-1"
                aria-label={t(oldest ? "admin-newest-first" : "admin-oldest-first")}
                title={t(oldest ? "admin-newest-first" : "admin-oldest-first")}
                onClick={() => set("order", oldest ? "" : "oldest")}
              >
                {t("admin-date")}
                <Icon name={oldest ? "action.up" : "action.down"} className="size-3.5" />
              </button>,
              t("admin-kind"),
              t("feedback-field-title"),
              t("admin-status"),
              t("admin-version"),
              t("admin-system"),
            ]}
          >
            {data.items.map((item) => (
              <tr
                key={item.ticket}
                className="border-b border-border last:border-0 hover:bg-bg-hover"
              >
                <td className="w-8 px-2 py-1.5">
                  <input
                    type="checkbox"
                    aria-label={t("admin-choose", { ticket: item.ticket })}
                    checked={chosen.has(item.ticket)}
                    onChange={() => {
                      const next = new Set(chosen);
                      if (!next.delete(item.ticket)) next.add(item.ticket);
                      setChosen(next);
                    }}
                  />
                </td>
                <td className="px-2 py-1.5 whitespace-nowrap">{time(item.createdAt)}</td>
                <td className="px-2 py-1.5 whitespace-nowrap">{t(`feedback-kind-${item.kind}`)}</td>
                <td className="min-w-60 px-2 py-1.5">
                  <button
                    type="button"
                    className="cursor-pointer text-left break-words text-accent underline"
                    onClick={() => go({ ticket: item.ticket })}
                  >
                    {item.title}
                  </button>
                </td>
                <td className="px-2 py-1.5 whitespace-nowrap">
                  {t(`admin-status-${item.status}`)}
                </td>
                <td className="px-2 py-1.5 whitespace-nowrap">{item.version}</td>
                <td className="px-2 py-1.5 whitespace-nowrap">{item.system}</td>
              </tr>
            ))}
          </Table>
        </div>
      )}
      {data && (
        <Pager
          page={page}
          size={data.pageSize}
          total={data.total}
          onPage={(next) => {
            setChosen(new Set());
            go({ page: next ? String(next) : "" });
          }}
        />
      )}

      {asked === "delete" && (
        <PasswordDialog
          title={t("admin-delete")}
          confirm={t("admin-delete")}
          danger
          onClose={() => setAsked(undefined)}
          onConfirm={async (password) => {
            await api.remove(tickets, password);
            setChosen(new Set());
            reload();
          }}
        >
          {t("admin-delete-text", { count: tickets.length })}
        </PasswordDialog>
      )}
      {(asked === "csv" || asked === "json") && (
        <PasswordDialog
          title={t("admin-export", { format: asked.toUpperCase() })}
          confirm={t("admin-export", { format: asked.toUpperCase() })}
          onClose={() => setAsked(undefined)}
          onConfirm={async (password) => {
            const file = await api.export(filter, asked === "csv", password);
            const link = document.createElement("a");
            link.href = URL.createObjectURL(file);
            link.download = `feedback.${asked}`;
            link.click();
            URL.revokeObjectURL(link.href);
          }}
        >
          {t("admin-export-text", { count: number(data?.total ?? 0) })}
        </PasswordDialog>
      )}
    </div>
  );
}
