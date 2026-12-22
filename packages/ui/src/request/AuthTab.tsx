import { useEffect, useState } from "react";
import type { EffectiveAuth } from "../bindings";
import { useApp } from "../context";
import { Field, Input, Select } from "../ui/field";
import { isSoap, type AnyRequestDraft } from "./model";

export interface AuthDraft {
  type: string;
  [key: string]: unknown;
}

const AUTH_TYPES = ["none", "inherit", "apikey", "bearer", "basic", "digest"] as const;
const isKnown = (type: string) => (AUTH_TYPES as readonly string[]).includes(type);
const str = (value: unknown, fallback = "") => (typeof value === "string" ? value : fallback);

/** Auth du nouveau type ; les champs communs à l'ancien sont repris. */
function converted(type: string, old: AuthDraft): AuthDraft {
  switch (type) {
    case "apikey":
      return {
        type,
        key: str(old.key, "X-Api-Key"),
        value: str(old.value),
        in: old.in === "query" ? "query" : "header",
      };
    case "bearer":
      return {
        type,
        token: str(old.token),
        ...(str(old.prefix) ? { prefix: str(old.prefix) } : {}),
      };
    case "basic":
    case "digest":
      return { type, username: str(old.username), password: str(old.password) };
    default:
      return { type };
  }
}

/** Champs de texte de chaque type : clé du brouillon → libellé. */
const FIELDS: Record<string, readonly string[]> = {
  apikey: ["key", "value"],
  bearer: ["token", "prefix"],
  basic: ["username", "password"],
  digest: ["username", "password"],
};

/** Type d'authentification, ses champs, et l'auth effective après héritage. */
export function AuthTab({
  collectionId,
  path,
  draft,
  onChange,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
  onChange(auth: AuthDraft): void;
}) {
  const { t } = useApp().i18n;
  const auth: AuthDraft = (isSoap(draft) ? undefined : draft.auth) ?? { type: "inherit" };
  const { type } = auth;
  const known = isKnown(type);

  return (
    <div className="flex max-w-2xl flex-col gap-3 p-3">
      <Field label={t("auth-type")}>
        <Select
          value={type}
          onChange={(e) => {
            if (e.target.value !== type) onChange(converted(e.target.value, auth));
          }}
        >
          {!known && <option value={type}>{type}</option>}
          {AUTH_TYPES.map((name) => (
            <option key={name} value={name}>
              {t(`auth-type-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {!known && <p className="text-fg-muted">{t("auth-unknown-hint", { type })}</p>}
      {(type === "inherit" || type === "none") && (
        <p className="text-fg-muted">{t(`auth-${type}-hint`)}</p>
      )}
      {FIELDS[type]?.map((name) => (
        <Field key={name} label={t(`auth-${name}`)}>
          <Input
            type={name === "password" ? "password" : "text"}
            placeholder={name === "prefix" ? t("auth-prefix-placeholder") : undefined}
            value={str(auth[name])}
            onChange={(e) => onChange({ ...auth, [name]: e.target.value })}
          />
        </Field>
      ))}
      {type === "apikey" && (
        <Field label={t("auth-in")}>
          <Select
            value={auth.in === "query" ? "query" : "header"}
            onChange={(e) => onChange({ ...auth, in: e.target.value })}
          >
            <option value="header">{t("auth-in-header")}</option>
            <option value="query">{t("auth-in-query")}</option>
          </Select>
        </Field>
      )}
      <Effective collectionId={collectionId} path={path} draft={draft} />
    </div>
  );
}

/** Auth réellement appliquée, calculée par le cœur pendant la frappe. */
function Effective({
  collectionId,
  path,
  draft,
}: {
  collectionId: string;
  path: string;
  draft: AnyRequestDraft;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [effective, setEffective] = useState<EffectiveAuth>();
  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      transport
        .requestAuth(collectionId, path, draft)
        .then((value) => live && setEffective(value))
        .catch(() => live && setEffective(undefined));
    }, 150);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [transport, collectionId, path, draft]);

  const describe = ({ kind, source }: EffectiveAuth) => {
    if (kind === "none" || !source) return t("auth-effective-none");
    const label = isKnown(kind) ? t(`auth-type-${kind}`) : kind;
    if (source.path === path) return `${t("auth-effective-own")} · ${label}`;
    const folder = source.path
      .replace(/\/_folder\.yaml$/, "")
      .split("/")
      .at(-1);
    return t("auth-inherited-from", {
      kind: label,
      source: folder === "collection" ? t("auth-source-collection") : (folder ?? source.path),
    });
  };
  return (
    <section className="flex flex-col gap-1 border-t border-border pt-3">
      <h2 className="font-semibold">{t("auth-effective")}</h2>
      <p className="text-fg-muted">
        {effective ? describe(effective) : t("auth-effective-loading")}
      </p>
    </section>
  );
}
