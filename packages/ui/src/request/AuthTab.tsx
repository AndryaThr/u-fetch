import { useEffect, useState } from "react";
import type { EffectiveAuth } from "../bindings";
import { PluginAuth } from "../advanced";
import { useApp, useSecretType } from "../context";
import { useEssential } from "../essential";
import { Field, Input, Select, Textarea } from "../ui/field";
import { TokenSection } from "../tokens/TokenSection";
import type { AnyRequestDraft } from "./model";

export interface AuthDraft {
  type: string;
  [key: string]: unknown;
}

const AUTH_TYPES = [
  "none",
  "inherit",
  "apikey",
  "bearer",
  "basic",
  "digest",
  "oauth2",
  "oauth1",
  "awsv4",
  "ntlm",
  "negotiate",
  "hawk",
  "edgegrid",
  "asap",
  "jwt",
  "plugin",
] as const;
/** Types de la version web réduite ; mêmes que `uf_core::essential`. */
const ESSENTIAL: readonly string[] = ["none", "inherit", "apikey", "bearer", "basic", "oauth2"];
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
    case "ntlm":
      return { type, username: str(old.username), password: str(old.password) };
    case "oauth2":
      return { type, grant: "authorization_code", pkce: true };
    default:
      return { type };
  }
}

/** Champ d'un type : libellé `auth-<name>`, clé `name` dans le fichier. */
interface FieldSpec {
  name: string;
  /** Liste : les options, la première étant la valeur par défaut du cœur. */
  options?: readonly string[];
  kind?: "password" | "area" | "check";
  /** Valeur employée quand le champ est vide, montrée en filigrane. */
  placeholder?: string;
  when?(auth: AuthDraft): boolean;
}

const PLACE: FieldSpec = { name: "addTo", options: ["header", "query"] };
const PASSWORD: FieldSpec = { name: "password", kind: "password" };
const PRIVATE_KEY: FieldSpec = { name: "privateKey", kind: "area" };
const grant = (auth: AuthDraft) => str(auth.grant, "authorization_code");
const inBrowser = (auth: AuthDraft) => ["authorization_code", "implicit"].includes(grant(auth));
const isHmac = (auth: AuthDraft) => str(auth.algorithm, "HS256").startsWith("HS");
const isRsa = (auth: AuthDraft) => str(auth.signatureMethod).startsWith("RSA");
const ASYMMETRIC = ["RS256", "RS384", "RS512", "PS256", "PS384", "PS512", "ES256", "ES384"];

const FIELDS: Record<string, readonly FieldSpec[]> = {
  apikey: [{ name: "key" }, { name: "value" }, { name: "in", options: ["header", "query"] }],
  bearer: [{ name: "token" }, { name: "prefix", placeholder: "Bearer" }],
  basic: [{ name: "username" }, PASSWORD],
  digest: [{ name: "username" }, PASSWORD],
  oauth2: [
    {
      name: "grant",
      options: ["authorization_code", "client_credentials", "password", "device_code", "implicit"],
    },
    { name: "authUrl", when: inBrowser },
    { name: "deviceUrl", when: (auth) => grant(auth) === "device_code" },
    { name: "tokenUrl", when: (auth) => grant(auth) !== "implicit" },
    { name: "clientId" },
    { name: "clientSecret", kind: "password", when: (auth) => grant(auth) !== "implicit" },
    {
      name: "clientAuth",
      options: ["body", "header"],
      when: (auth) => grant(auth) !== "implicit",
    },
    { name: "username", when: (auth) => grant(auth) === "password" },
    { ...PASSWORD, when: (auth) => grant(auth) === "password" },
    { name: "scope" },
    { name: "audience" },
    { name: "pkce", kind: "check", when: (auth) => grant(auth) === "authorization_code" },
    { name: "redirectUri", placeholder: "http://127.0.0.1", when: inBrowser },
    { name: "revocationUrl" },
    PLACE,
    { name: "tokenName" },
  ],
  oauth1: [
    {
      name: "signatureMethod",
      options: ["HMAC-SHA1", "HMAC-SHA256", "RSA-SHA1", "RSA-SHA256", "PLAINTEXT"],
    },
    { name: "consumerKey" },
    {
      name: "consumerSecret",
      kind: "password",
      when: (auth) => !isRsa(auth),
    },
    { ...PRIVATE_KEY, when: (auth) => isRsa(auth) },
    { name: "token" },
    { name: "tokenSecret", kind: "password" },
    { name: "realm" },
  ],
  awsv4: [
    { name: "accessKey" },
    { name: "secretKey", kind: "password" },
    { name: "sessionToken" },
    { name: "region", placeholder: "us-east-1" },
    { name: "service", placeholder: "execute-api" },
  ],
  ntlm: [{ name: "username" }, PASSWORD, { name: "domain" }],
  hawk: [{ name: "id" }, { name: "key" }, { name: "ext" }, { name: "app" }, { name: "dlg" }],
  edgegrid: [
    { name: "clientToken" },
    { name: "clientSecret", kind: "password" },
    { name: "accessToken" },
    { name: "headersToSign", placeholder: "X-Test1, X-Test2" },
  ],
  asap: [
    { name: "algorithm", options: ASYMMETRIC },
    { name: "issuer" },
    { name: "audience" },
    { name: "keyId" },
    PRIVATE_KEY,
  ],
  jwt: [
    { name: "algorithm", options: ["HS256", "HS384", "HS512", ...ASYMMETRIC] },
    { name: "secret", kind: "password", when: isHmac },
    { name: "secretBase64", kind: "check", when: isHmac },
    { ...PRIVATE_KEY, when: (auth) => !isHmac(auth) },
    { name: "payload", kind: "area", placeholder: '{"sub": "…"}' },
    PLACE,
    {
      name: "headerPrefix",
      placeholder: "Bearer",
      when: (auth) => auth.addTo !== "query",
    },
  ],
};

/** Codes affichés tels quels ; les autres options ont une traduction. */
const isCode = (option: string) => /^[A-Z]/.test(option);

function AuthField({
  spec: { name, options, kind, placeholder },
  auth,
  onChange,
}: {
  spec: FieldSpec;
  auth: AuthDraft;
  onChange(auth: AuthDraft): void;
}) {
  const secretType = useSecretType();
  const { t } = useApp().i18n;
  const set = (value: unknown) => {
    // Un champ vidé quitte le fichier : le cœur applique alors sa valeur par défaut.
    const { [name]: _, ...rest } = auth;
    onChange(value === "" && placeholder ? (rest as AuthDraft) : { ...auth, [name]: value });
  };
  const label = t(`auth-${name}`);
  const value = str(auth[name]);
  if (kind === "check") {
    return (
      <label className="flex items-center gap-2">
        <input
          type="checkbox"
          checked={auth[name] === true}
          onChange={(e) => set(e.target.checked)}
        />
        {label}
      </label>
    );
  }
  if (options) {
    return (
      <Field label={label}>
        <Select value={value || options[0]} onChange={(e) => set(e.target.value)}>
          {/* Valeur écrite à la main (variable, par exemple) : conservée. */}
          {value && !options.includes(value) && <option value={value}>{value}</option>}
          {options.map((option) => (
            <option key={option} value={option}>
              {isCode(option) ? option : t(`auth-option-${option.replaceAll("_", "-")}`)}
            </option>
          ))}
        </Select>
      </Field>
    );
  }
  return (
    <Field label={label}>
      {kind === "area" ? (
        <Textarea
          rows={5}
          className="font-mono"
          placeholder={placeholder}
          value={value}
          onChange={(e) => set(e.target.value)}
        />
      ) : (
        <Input
          type={kind === "password" ? secretType : "text"}
          placeholder={placeholder}
          value={value}
          onChange={(e) => set(e.target.value)}
        />
      )}
    </Field>
  );
}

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
  const auth: AuthDraft = draft.auth ?? { type: "inherit" };
  const { type } = auth;
  const known = isKnown(type);
  const essential = useEssential();
  const types = AUTH_TYPES.filter((name) => !essential || ESSENTIAL.includes(name));
  // Réglée sur le bureau : montrée, pas modifiable ici.
  const foreign = known && essential && !ESSENTIAL.includes(type);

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
          {foreign && <option value={type}>{t(`auth-type-${type}`)}</option>}
          {types.map((name) => (
            <option key={name} value={name}>
              {t(`auth-type-${name}`)}
            </option>
          ))}
        </Select>
      </Field>
      {!known && <p className="text-fg-muted">{t("auth-unknown-hint", { type })}</p>}
      {(type === "inherit" || type === "none" || type === "negotiate") && !foreign && (
        <p className="text-fg-muted">{t(`auth-${type}-hint`)}</p>
      )}
      {(foreign ? undefined : FIELDS[type])
        ?.filter((spec) => spec.when?.(auth) ?? true)
        .map((spec) => (
          <AuthField key={spec.name} spec={spec} auth={auth} onChange={onChange} />
        ))}
      {type === "plugin" && !foreign && (
        <PluginAuth collectionId={collectionId} auth={auth} onChange={onChange} />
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
    <>
      {effective?.kind === "oauth2" && (
        <TokenSection collectionId={collectionId} path={path} draft={draft} auth={effective} />
      )}
      <section className="flex flex-col gap-1 border-t border-border pt-3">
        <h2 className="font-semibold">{t("auth-effective")}</h2>
        <p className="text-fg-muted">
          {effective ? describe(effective) : t("auth-effective-loading")}
        </p>
      </section>
    </>
  );
}
