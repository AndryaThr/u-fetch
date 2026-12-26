import { useRef, useState, type ReactNode } from "react";
import type { CoreError } from "../bindings";
import { useApp } from "../context";
import { KeyValueTable } from "../request/KeyValueTable";
import type { KeyValueDraft } from "../request/model";
import { Button } from "../ui/button";
import { Select, Textarea } from "../ui/field";
import { useLocal } from "../ui/local";
import { ErrorText } from "../ui/notice";
import { PathField } from "../ui/path-field";
import { CellInput, RowsTable } from "../ui/table";
import { SecretInput } from "../variables/SecretPromptDialog";
import { labelId } from "./settings";
import { ShortcutsSetting } from "./ShortcutsSetting";

/** Hôtes d'une entrée, écrits sur une ligne. */
const joined = (hosts: unknown) => (Array.isArray(hosts) ? hosts.join(", ") : "");
const split = (hosts: string) => hosts.split(/[,;\s]+/).filter(Boolean);

type Row = Record<string, unknown>;
type Client = Row & { hosts: string; kind: "pem" | "pfx"; typed: string };
/** Noms de formats de fichier : les mêmes dans toutes les langues. */
const FORMATS: Record<Client["kind"], string> = { pem: "PEM", pfx: "PKCS#12 (PFX)" };

/** Contenu d'une liste : ses lignes à l'écran, et leur forme dans le fichier. */
interface ListKind<T extends object> {
  toRows(value: unknown): T[];
  toValue(rows: readonly T[]): unknown[];
}
const HOSTS: ListKind<{ value: string }> = {
  toRows: (value) => ((value as string[] | undefined) ?? []).map((item) => ({ value: item })),
  toValue: (rows) => rows.map((row) => row.value.trim()),
};
const PLAIN: ListKind<Row> = {
  toRows: (value) => (value as Row[] | undefined) ?? [],
  toValue: (rows) => [...rows],
};
const AUTHORITIES: ListKind<Row> = {
  toRows: (value) =>
    ((value as Row[] | undefined) ?? []).map((row) => ({ ...row, hosts: joined(row.hosts) })),
  toValue: (rows) => rows.map((row) => ({ ...row, hosts: split(String(row.hosts)) })),
};
const CLIENTS: ListKind<Client> = {
  toRows: (value) =>
    ((value as Row[] | undefined) ?? []).map((row) => ({
      ...row,
      hosts: joined(row.hosts),
      kind: row.pfx === undefined ? "pem" : "pfx",
      typed: "",
    })),
  toValue: (rows) =>
    rows.map(({ kind, cert, key, pfx, hosts, ...rest }) => ({
      ...rest,
      typed: undefined,
      hosts: split(hosts),
      ...(kind === "pfx" ? { pfx: pfx ?? "" } : { cert, key }),
    })),
};

/** Quitter une ligne l'enregistre ; un bouton ou une case, tout de suite. */
const typing = () =>
  document.activeElement instanceof HTMLInputElement && document.activeElement.type !== "checkbox";

/**
 * Liste des paramètres : lignes éditées sur place, enregistrées quand on quitte la ligne.
 * Le cœur refuse une entrée invalide ; l'erreur s'affiche sous elle, et rien n'est écrit.
 */
function EditableList<T extends object>({
  path,
  kind,
  before,
  children,
}: {
  path: string;
  kind: ListKind<T>;
  /** Ce qui doit être fait avant d'écrire (garder un secret), et qui peut changer les lignes. */
  before?(rows: readonly T[]): Promise<readonly T[]>;
  children(
    rows: readonly T[],
    change: (rows: T[]) => void,
    problem: (index: number) => ReactNode,
  ): ReactNode;
}) {
  const { settings } = useApp();
  const [rows, setRows] = useLocal(settings.get<unknown>(path), kind.toRows, kind.toValue);
  const [error, setError] = useState<CoreError>();
  const dirty = useRef(false);
  const latest = useRef<readonly T[]>(rows);

  const commit = async () => {
    if (!dirty.current) return;
    dirty.current = false;
    try {
      if (before) setRows([...(latest.current = await before(latest.current))]);
      await settings.set(path, kind.toValue(latest.current));
      setError(undefined);
    } catch (reason) {
      dirty.current = true;
      setError(reason as CoreError);
    }
  };
  const change = (next: T[]) => {
    latest.current = next;
    dirty.current = true;
    setRows(next);
    if (!typing()) void commit();
  };
  const wrong = error?.args.index;
  return (
    <div
      className="flex w-full flex-col gap-1"
      onBlur={(e) => {
        const row = e.target.closest("tr");
        if (!row || !e.relatedTarget || !row.contains(e.relatedTarget)) void commit();
      }}
    >
      {/* `change` ne lit les refs qu'au moment d'un événement. */}
      {/* oxlint-disable-next-line react/refs */}
      {children(rows, change, (index) => error && wrong === index && <ErrorText error={error} />)}
      {error && wrong === undefined && <ErrorText error={error} />}
    </div>
  );
}

function HostList({ path, label }: { path: string; label: string }) {
  const { t } = useApp().i18n;
  return (
    <EditableList path={path} kind={HOSTS}>
      {(rows, change, problem) => (
        <RowsTable
          label={label}
          columns={["settings-list-host"]}
          rows={rows}
          blank={{ value: "" }}
          add={t("settings-list-add-host")}
          empty={t("settings-list-no-host")}
          reorder={false}
          problem={problem}
          onChange={change}
        >
          {(row, update, index) => (
            <td>
              <CellInput
                aria-label={t("settings-list-host")}
                aria-invalid={!!problem(index)}
                placeholder="*.internal.test"
                value={row.value}
                onChange={(e) => update({ value: e.target.value })}
              />
            </td>
          )}
        </RowsTable>
      )}
    </EditableList>
  );
}

function Headers({ path, label }: { path: string; label: string }) {
  return (
    <EditableList path={path} kind={PLAIN}>
      {(rows, change, problem) => (
        <KeyValueTable
          noun="header"
          label={label}
          rows={rows as unknown as readonly KeyValueDraft[]}
          problem={problem}
          onChange={(next) => change(next as unknown as Row[])}
        />
      )}
    </EditableList>
  );
}

function DnsList({ path, label }: { path: string; label: string }) {
  const { t } = useApp().i18n;
  return (
    <EditableList path={path} kind={PLAIN}>
      {(rows, change, problem) => (
        <RowsTable
          label={label}
          columns={["settings-list-host", "settings-list-address"]}
          rows={rows}
          blank={{ host: "", address: "" } as Row}
          add={t("settings-list-add-dns")}
          empty={t("settings-list-no-dns")}
          reorder={false}
          problem={problem}
          onChange={change}
        >
          {(row, update) => (
            <>
              <td>
                <CellInput
                  aria-label={t("settings-list-host")}
                  placeholder="api.example.test"
                  value={String(row.host ?? "")}
                  onChange={(e) => update({ host: e.target.value })}
                />
              </td>
              <td>
                <CellInput
                  aria-label={t("settings-list-address")}
                  placeholder="10.0.0.5"
                  value={String(row.address ?? "")}
                  onChange={(e) => update({ address: e.target.value })}
                />
              </td>
            </>
          )}
        </RowsTable>
      )}
    </EditableList>
  );
}

function HostsCell({ value, onChange }: { value: string; onChange(value: string): void }) {
  const { t } = useApp().i18n;
  return (
    <td className="align-top">
      <CellInput
        aria-label={t("settings-list-hosts")}
        placeholder={t("settings-list-all-hosts")}
        value={value}
        onChange={(e) => onChange(e.target.value)}
      />
    </td>
  );
}

function AuthorityList({ path, label }: { path: string; label: string }) {
  const { t } = useApp().i18n;
  return (
    <EditableList path={path} kind={AUTHORITIES}>
      {(rows, change, problem) => (
        <RowsTable
          label={label}
          columns={["settings-list-certificate", "settings-list-hosts"]}
          rows={rows}
          blank={{ path: "", hosts: "" } as Row}
          add={t("settings-list-add-ca")}
          empty={t("settings-list-no-ca")}
          reorder={false}
          problem={problem}
          onChange={change}
        >
          {(row, update) => (
            <>
              <td className="align-top">
                <PathField
                  as={CellInput}
                  aria-label={t("settings-list-certificate")}
                  extensions={["pem", "crt", "cer"]}
                  value={String(row.path ?? "")}
                  onChange={(value) => update({ path: value })}
                />
              </td>
              <HostsCell value={String(row.hosts)} onChange={(hosts) => update({ hosts })} />
            </>
          )}
        </RowsTable>
      )}
    </EditableList>
  );
}

function ClientList({ path, label }: { path: string; label: string }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  // Une phrase de passe devient une variable globale secrète ; le fichier n'en a que le nom.
  const keep = (rows: readonly Client[]) =>
    Promise.all(
      rows.map(async (row) => {
        if (!row.typed) return row;
        const name = row.passphraseSecret
          ? String(row.passphraseSecret)
          : `client-certificate-${crypto.randomUUID().slice(0, 8)}`;
        await transport.globalSet(name, row.typed, true);
        return { ...row, passphraseSecret: name, typed: "" };
      }),
    );
  return (
    <EditableList path={path} kind={CLIENTS} before={keep}>
      {(rows, change, problem) => (
        <RowsTable<Client>
          label={label}
          className="min-w-160"
          columns={[
            "settings-list-hosts",
            "settings-list-kind",
            "settings-list-files",
            "settings-list-passphrase",
          ]}
          rows={rows}
          blank={{ hosts: "", kind: "pem", typed: "" }}
          add={t("settings-list-add-client")}
          empty={t("settings-list-no-client")}
          problem={problem}
          onChange={change}
        >
          {(row, update) => {
            const file = (key: "cert" | "key" | "pfx", extensions: string[]) => (
              <PathField
                as={CellInput}
                secret
                aria-label={t(`settings-list-${key}`)}
                placeholder={t(`settings-list-${key}`)}
                extensions={extensions}
                value={String(row[key] ?? "")}
                onChange={(value) => update({ [key]: value })}
              />
            );
            return (
              <>
                <HostsCell value={row.hosts} onChange={(hosts) => update({ hosts })} />
                <td className="align-top">
                  <Select
                    className="w-full rounded-none border-transparent bg-transparent"
                    aria-label={t("settings-list-kind")}
                    value={row.kind}
                    onChange={(e) => update({ kind: e.target.value as Client["kind"] })}
                  >
                    <option value="pem">{FORMATS.pem}</option>
                    <option value="pfx">{FORMATS.pfx}</option>
                  </Select>
                </td>
                <td className="align-top">
                  {row.kind === "pfx" ? (
                    file("pfx", ["pfx", "p12"])
                  ) : (
                    <>
                      {file("cert", ["pem", "crt", "cer"])}
                      {file("key", ["pem", "key"])}
                    </>
                  )}
                </td>
                <td className="p-1 align-top">
                  <SecretInput
                    label={t("settings-list-passphrase")}
                    placeholder={t(
                      row.passphraseSecret
                        ? "settings-list-passphrase-kept"
                        : "settings-list-passphrase-none",
                    )}
                    value={row.typed}
                    onChange={(typed) => update({ typed })}
                  />
                </td>
              </>
            );
          }}
        </RowsTable>
      )}
    </EditableList>
  );
}

/** Liste brute, pour en coller une longue ou modifier un champ que l'écran ne montre pas. */
function JsonList({ path, id, describedBy }: { path: string; id: string; describedBy: string }) {
  const { i18n, settings } = useApp();
  const [error, setError] = useState<CoreError>();
  const text = JSON.stringify(settings.get<unknown>(path) ?? [], null, 2);
  return (
    <>
      <Textarea
        key={text}
        id={id}
        aria-describedby={describedBy}
        aria-invalid={!!error}
        className="w-full font-editor"
        rows={Math.min(16, text.split("\n").length + 1)}
        defaultValue={text}
        onBlur={(e) => {
          if (e.target.value === text) return;
          let next: unknown;
          try {
            next = JSON.parse(e.target.value);
          } catch {
            // Une saisie incomplète a le même message qu'un objet seul.
          }
          if (Array.isArray(next))
            settings.set(path, next).then(() => setError(undefined), setError);
          else setError({ code: "settings-list-invalid", args: {} });
        }}
      />
      {error && <ErrorText error={error} />}
      <span className="text-fg-muted">{i18n.t("settings-list-json-hint")}</span>
    </>
  );
}

const EDITORS: Record<string, (props: { path: string; label: string }) => ReactNode> = {
  shortcuts: () => <ShortcutsSetting />,
  "captureProxy.ignoreHosts": HostList,
  "proxy.exclude": HostList,
  "response.previewSites": HostList,
  "requestDefaults.defaultHeaders": Headers,
  "requestDefaults.dnsOverrides": DnsList,
  caCertificates: AuthorityList,
  clientCertificates: ClientList,
};

export function ListSetting({
  path,
  id,
  describedBy,
}: {
  path: string;
  id: string;
  describedBy: string;
}) {
  const { t } = useApp().i18n;
  const Editor = EDITORS[path];
  const [json, setJson] = useState(!Editor);
  return (
    <div className="flex w-full flex-col gap-1">
      {json || !Editor ? (
        <JsonList path={path} id={id} describedBy={describedBy} />
      ) : (
        <Editor path={path} label={t(labelId(path))} />
      )}
      {Editor && (
        <Button
          variant="ghost"
          className="self-end"
          aria-pressed={json}
          onClick={() => setJson(!json)}
        >
          {t("settings-list-json")}
        </Button>
      )}
    </div>
  );
}
