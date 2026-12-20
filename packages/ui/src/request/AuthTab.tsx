import { createMemo, For, Match, Show, Switch } from "solid-js";
import type { EffectiveAuth } from "../bindings";
import { useApp } from "../context";

export interface AuthDraft {
  type: string;
  [key: string]: unknown;
}

const AUTH_TYPES = ["none", "inherit", "apikey", "bearer", "basic", "digest"] as const;

const str = (value: unknown, fallback = "") => (typeof value === "string" ? value : fallback);

/** Onglet Auth : sélecteur de type, formulaire par type et auth effective héritée. */
export function AuthTab(props: {
  auth: AuthDraft | undefined;
  effective: EffectiveAuth | undefined;
  path: string;
  onChange(auth: AuthDraft | undefined): void;
}) {
  const { t } = useApp().i18n;
  const current = () => props.auth?.type ?? "inherit";
  const effectiveConfig = () => (props.effective?.config ?? undefined) as AuthDraft | undefined;

  const changeType = (type: string) => {
    if (type === current()) return;
    const old: AuthDraft = props.auth ?? { type: "inherit" };
    switch (type) {
      case "none":
      case "inherit":
        props.onChange({ type });
        break;
      case "apikey":
        props.onChange({
          type,
          key: str(old.key, "X-Api-Key"),
          value: str(old.value),
          in: old.in === "query" ? "query" : "header",
        });
        break;
      case "bearer": {
        const next: AuthDraft = { type, token: str(old.token) };
        if (str(old.prefix) !== "") next.prefix = str(old.prefix);
        props.onChange(next);
        break;
      }
      case "basic":
      case "digest":
        props.onChange({ type, username: str(old.username), password: str(old.password) });
        break;
    }
  };
  const patch = (changes: Record<string, unknown>) => {
    if (!props.auth) return;
    props.onChange({ ...props.auth, ...changes });
  };
  const kindLabel = (kind: string) => {
    const known = (AUTH_TYPES as readonly string[]).includes(kind);
    return known ? t(`auth-type-${kind}`) : kind;
  };
  const sourceLabel = (path: string): string => {
    if (path.endsWith("/_folder.yaml")) {
      const dir = path.slice(0, -"/_folder.yaml".length);
      const name = dir.split("/").filter(Boolean).at(-1) ?? dir;
      return name === "collection" ? t("auth-source-collection") : name;
    }
    return path;
  };
  const effectiveSource = createMemo(() => {
    const effective = props.effective;
    if (!effective || effective.kind === "none") return undefined;
    const source = effective.source;
    if (!source) return undefined;
    if (source.path === props.path) return t("auth-effective-own");
    return t("auth-inherited-from", {
      kind: kindLabel(effective.kind),
      source: sourceLabel(source.path),
    });
  });
  const unknownType = () =>
    current() !== "inherit" && !(AUTH_TYPES as readonly string[]).includes(current());

  return (
    <div class="uf-auth-tab">
      <label class="uf-request-field">
        <span>{t("auth-type")}</span>
        <select value={current()} onChange={(e) => changeType(e.currentTarget.value)}>
          <Show when={unknownType()}>
            <option value={current()}>{current()}</option>
          </Show>
          <For each={AUTH_TYPES}>
            {(type) => <option value={type}>{t(`auth-type-${type}`)}</option>}
          </For>
        </select>
      </label>

      <Show when={unknownType()}>
        <p class="uf-muted">{t("auth-unknown-hint", { type: current() })}</p>
      </Show>

      <Show when={!unknownType()}>
        <Switch>
          <Match when={current() === "inherit"}>
            <p class="uf-muted">{t("auth-inherit-hint")}</p>
          </Match>
          <Match when={current() === "apikey"}>
            <div class="uf-auth-fields">
              <label class="uf-request-field">
                <span>{t("auth-key")}</span>
                <input
                  type="text"
                  value={str(props.auth?.key)}
                  spellcheck={false}
                  onInput={(e) => patch({ key: e.currentTarget.value })}
                />
              </label>
              <label class="uf-request-field">
                <span>{t("auth-value")}</span>
                <input
                  type="text"
                  value={str(props.auth?.value)}
                  spellcheck={false}
                  onInput={(e) => patch({ value: e.currentTarget.value })}
                />
              </label>
              <label class="uf-request-field">
                <span>{t("auth-in")}</span>
                <select
                  value={props.auth?.in === "query" ? "query" : "header"}
                  onChange={(e) => patch({ in: e.currentTarget.value })}
                >
                  <option value="header">{t("auth-in-header")}</option>
                  <option value="query">{t("auth-in-query")}</option>
                </select>
              </label>
            </div>
          </Match>
          <Match when={current() === "bearer"}>
            <div class="uf-auth-fields">
              <label class="uf-request-field">
                <span>{t("auth-token")}</span>
                <input
                  type="text"
                  value={str(props.auth?.token)}
                  spellcheck={false}
                  onInput={(e) => patch({ token: e.currentTarget.value })}
                />
              </label>
              <label class="uf-request-field">
                <span>{t("auth-prefix")}</span>
                <input
                  type="text"
                  value={str(props.auth?.prefix)}
                  placeholder={t("auth-prefix-placeholder")}
                  spellcheck={false}
                  onInput={(e) => patch({ prefix: e.currentTarget.value })}
                />
              </label>
            </div>
          </Match>
          <Match when={current() === "basic" || current() === "digest"}>
            <div class="uf-auth-fields">
              <label class="uf-request-field">
                <span>{t("auth-username")}</span>
                <input
                  type="text"
                  value={str(props.auth?.username)}
                  spellcheck={false}
                  onInput={(e) => patch({ username: e.currentTarget.value })}
                />
              </label>
              <label class="uf-request-field">
                <span>{t("auth-password")}</span>
                <input
                  type="password"
                  value={str(props.auth?.password)}
                  spellcheck={false}
                  onInput={(e) => patch({ password: e.currentTarget.value })}
                />
              </label>
            </div>
          </Match>
          <Match when={current() === "none"}>
            <p class="uf-muted">{t("auth-none-hint")}</p>
          </Match>
        </Switch>
      </Show>

      <section class="uf-auth-effective" aria-label={t("auth-effective")}>
        <h3>{t("auth-effective")}</h3>
        <Show
          when={props.effective}
          fallback={<p class="uf-muted">{t("auth-effective-loading")}</p>}
        >
          <p>
            {props.effective?.kind === "none"
              ? t("auth-effective-none")
              : (effectiveSource() ?? t("auth-effective-none"))}
          </p>
          <Show
            when={
              props.effective?.kind !== "none" &&
              props.effective?.kind !== "inherit" &&
              effectiveConfig()?.type
            }
          >
            <p class="uf-muted">
              {t("auth-effective-kind", { kind: kindLabel(props.effective?.kind ?? "none") })}
            </p>
          </Show>
        </Show>
      </section>
    </div>
  );
}
