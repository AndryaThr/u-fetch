import { createSignal, For, Index, Match, onMount, Show, Switch } from "solid-js";
import type {
  CoreError,
  EnvironmentsState,
  EnvironmentView,
  JsonValue,
  TeamState,
} from "../bindings";
import { useApp } from "../context";
import { Icon } from "../icons";
import { Dialog } from "../shell/Dialog";

interface DraftVariable {
  name?: string;
  value?: string | null;
  description?: string | null;
  secret?: boolean;
  enabled?: boolean;
  [key: string]: unknown;
}

interface EnvDraft {
  format: number;
  id: string;
  name: string;
  color?: string | null;
  protected?: boolean;
  variables?: DraftVariable[];
  [key: string]: unknown;
}

interface GlobalDraft {
  name: string;
  value: string;
  secret: boolean;
}

const NEW = "new";

/** Éditeur tabulaire des environnements, des variables de collection et globales. */
export function VariablesDialog(props: {
  collectionId: string;
  onClose(): void;
  onState?(state: EnvironmentsState): void;
}) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [state, setState] = createSignal<EnvironmentsState>();
  const [selected, setSelected] = createSignal<string>("globals");
  const [draft, setDraft] = createSignal<EnvDraft>();
  const [globalsDraft, setGlobalsDraft] = createSignal<GlobalDraft[]>([]);
  const [secretValues, setSecretValues] = createSignal<Record<number, string>>({});
  const [revealed, setRevealed] = createSignal<Record<number, boolean>>({});
  const [error, setError] = createSignal<CoreError>();
  const [busy, setBusy] = createSignal(false);
  const [team, setTeam] = createSignal<TeamState>();
  const [teamName, setTeamName] = createSignal("");
  const [teamKey, setTeamKey] = createSignal("");

  const applyState = (next: EnvironmentsState) => {
    setState(next);
    props.onState?.(next);
  };
  const run = (action: () => Promise<void>) => {
    setError(undefined);
    setBusy(true);
    action()
      .catch((reason: CoreError) => setError(reason))
      .finally(() => setBusy(false));
  };
  const selectedEnv = (): EnvironmentView | undefined => {
    const key = selected();
    if (!key.startsWith("env:")) return undefined;
    const id = key.slice(4);
    return state()?.environments.find((env) => env.id === id);
  };
  const isEnvTab = () => selected() === NEW || selected().startsWith("env:");
  const select = (key: string) => {
    setSelected(key);
    setSecretValues({});
    setRevealed({});
    if (key.startsWith("env:")) {
      const env = state()?.environments.find((candidate) => candidate.id === key.slice(4));
      if (env) setDraft(structuredClone(env.draft) as EnvDraft);
    } else if (key === NEW) {
      const name = t("variables-new-default-name");
      setDraft({ format: 1, id: "", name, color: null, protected: false, variables: [] });
    } else if (key === "globals") {
      setGlobalsDraft((state()?.globals ?? []).map((g) => ({ ...g })));
    }
  };

  onMount(() => {
    run(async () => {
      const next = await transport.environmentsList(props.collectionId);
      applyState(next);
      const active = next.environments.find((env) => env.active)?.id;
      const first = active ?? next.environments[0]?.id;
      select(first ? `env:${first}` : "globals");
    });
    transport
      .teamState(props.collectionId)
      .then(setTeam)
      .catch(() => {});
  });

  const addRecipient = () => {
    const name = teamName().trim();
    const key = teamKey().trim();
    if (name === "" || key === "") return;
    run(async () => {
      setTeam(await transport.teamRecipientAdd(props.collectionId, name, key));
      setTeamName("");
      setTeamKey("");
    });
  };
  const removeRecipient = (nameOrKey: string) =>
    run(async () => {
      setTeam(await transport.teamRecipientRemove(props.collectionId, nameOrKey));
    });

  const vars = () => draft()?.variables ?? [];
  const patchDraft = (patch: Partial<EnvDraft>) => {
    const current = draft();
    if (current) setDraft({ ...current, ...patch });
  };
  const patchVar = (index: number, patch: Partial<DraftVariable>) => {
    const current = draft();
    if (!current) return;
    setDraft({
      ...current,
      variables: (current.variables ?? []).map((row, i) =>
        i === index ? { ...row, ...patch } : row,
      ),
    });
  };
  const addVar = () => {
    const current = draft();
    if (!current) return;
    setDraft({
      ...current,
      variables: [
        ...(current.variables ?? []),
        { name: "", value: "", description: "", secret: false, enabled: true },
      ],
    });
  };
  const removeVar = (index: number) => {
    const current = draft();
    if (!current) return;
    setDraft({ ...current, variables: (current.variables ?? []).filter((_, i) => i !== index) });
  };
  const viewVar = (name: string | undefined) =>
    selectedEnv()?.variables.find((variable) => variable.name === name);
  const currentOf = (row: DraftVariable) => viewVar(row.name)?.current ?? row.value ?? "";

  const saveEnvironment = () => {
    const current = draft();
    if (!current) return;
    const beforeIds = new Set((state()?.environments ?? []).map((env) => env.id));
    const variables = (current.variables ?? [])
      .filter((row) => (row.name ?? "").trim() !== "")
      .map((row) => {
        const copy = { ...row, name: (row.name ?? "").trim() };
        if (copy.secret) delete copy.value;
        return copy;
      });
    const secretRows = variables
      .map((row, index) => ({ name: (row.name ?? "").trim(), value: secretValues()[index] ?? "" }))
      .filter((row) => row.name !== "" && row.value !== "");
    run(async () => {
      let next = await transport.environmentSave(
        props.collectionId,
        { ...current, variables } as unknown as JsonValue,
        selectedEnv()?.path ?? null,
      );
      const editedId = selectedEnv()?.id;
      const created = editedId
        ? undefined
        : next.environments.find((env) => !beforeIds.has(env.id));
      const envId = editedId ?? created?.id;
      if (envId && secretRows.length > 0) {
        for (const row of secretRows) {
          await transport.secretSet(props.collectionId, envId, row.name, row.value);
        }
        next = await transport.environmentsList(props.collectionId);
      }
      applyState(next);
      setSecretValues({});
      setRevealed({});
      if (!editedId) {
        const fresh = created ?? next.environments.find((env) => !beforeIds.has(env.id));
        if (fresh) select(`env:${fresh.id}`);
      }
    });
  };
  const activate = (id: string) =>
    run(async () => applyState(await transport.environmentActivate(props.collectionId, id)));
  const removeEnvironment = (env: EnvironmentView) => {
    if (!window.confirm(t("variables-delete-confirm", { name: env.name }))) return;
    run(async () => {
      const next = await transport.environmentDelete(props.collectionId, env.path);
      applyState(next);
      select(next.active ? `env:${next.active}` : "globals");
    });
  };
  const applyCurrent = (scope: "environment" | "collection", row: DraftVariable, value: string) => {
    const env = selectedEnv();
    const name = row.name ?? "";
    if (!name) return;
    run(async () => {
      const next = await transport.variableSetCurrent(
        props.collectionId,
        scope,
        scope === "environment" ? (env?.id ?? null) : null,
        name,
        value === "" ? null : value,
      );
      applyState(next);
    });
  };
  const patchGlobal = (index: number, patch: Partial<GlobalDraft>) =>
    setGlobalsDraft((rows) => rows.map((row, i) => (i === index ? { ...row, ...patch } : row)));
  const saveGlobals = () => {
    const before = state()?.globals ?? [];
    const rows = globalsDraft().filter((row) => row.name.trim() !== "");
    run(async () => {
      for (const old of before) {
        if (!rows.some((row) => row.name === old.name)) {
          await transport.globalDelete(old.name);
        }
      }
      let last = state()?.globals ?? [];
      for (const row of rows) last = await transport.globalSet(row.name, row.value, row.secret);
      const current = state();
      if (current) {
        const next = { ...current, globals: last };
        applyState(next);
      }
      setGlobalsDraft(last.map((row) => ({ ...row })));
    });
  };

  return (
    <Dialog
      title={t("variables-title")}
      onClose={props.onClose}
      busy={busy()}
      class="uf-dialog-wide"
    >
      <Show when={state()} fallback={<p class="uf-muted">{t("variables-loading")}</p>}>
        <div class="uf-vars-layout">
          <nav class="uf-vars-nav" aria-label={t("variables-scopes")}>
            <For each={state()!.environments}>
              {(env) => (
                <button
                  type="button"
                  classList={{ "uf-vars-selected": selected() === `env:${env.id}` }}
                  aria-pressed={selected() === `env:${env.id}`}
                  onClick={() => select(`env:${env.id}`)}
                >
                  <span
                    class="uf-vars-dot"
                    style={{ background: env.color ?? "var(--uf-color-fg-muted)" }}
                  />
                  {env.name}
                  <Show when={env.active}>
                    <span class="uf-badge">{t("variables-active")}</span>
                  </Show>
                  <Show when={env.protected}>
                    <Icon name="env.protected" label={t("variables-protected")} />
                  </Show>
                </button>
              )}
            </For>
            <button type="button" class="uf-link" onClick={() => select(NEW)}>
              <Icon name="action.new" /> {t("variables-new-environment")}
            </button>
            <hr />
            <button
              type="button"
              classList={{ "uf-vars-selected": selected() === "collection" }}
              aria-pressed={selected() === "collection"}
              onClick={() => select("collection")}
            >
              {t("variables-collection")}
            </button>
            <button
              type="button"
              classList={{ "uf-vars-selected": selected() === "globals" }}
              aria-pressed={selected() === "globals"}
              onClick={() => select("globals")}
            >
              {t("variables-globals")}
            </button>
            <button
              type="button"
              classList={{ "uf-vars-selected": selected() === "team" }}
              aria-pressed={selected() === "team"}
              onClick={() => select("team")}
            >
              {t("team-title")}
            </button>
          </nav>
          <div class="uf-vars-editor">
            <Show when={error()}>
              {(reason) => (
                <p class="uf-error" role="alert">
                  {i18n.error(reason())}
                </p>
              )}
            </Show>
            <Switch>
              <Match when={isEnvTab() && draft()}>
                <div class="uf-vars-env">
                  <div class="uf-vars-meta">
                    <label class="uf-request-field">
                      <span>{t("variables-name")}</span>
                      <input
                        type="text"
                        value={draft()!.name}
                        onInput={(e) => patchDraft({ name: e.currentTarget.value })}
                      />
                    </label>
                    <label class="uf-request-field">
                      <span>{t("variables-color")}</span>
                      <input
                        type="text"
                        value={draft()!.color ?? ""}
                        placeholder={t("variables-color-placeholder")}
                        onInput={(e) => patchDraft({ color: e.currentTarget.value })}
                      />
                    </label>
                    <label class="uf-check">
                      <input
                        type="checkbox"
                        checked={draft()!.protected === true}
                        onChange={(e) => patchDraft({ protected: e.currentTarget.checked })}
                      />
                      {t("variables-protected")}
                    </label>
                    <Show when={selectedEnv()}>
                      {(env) => (
                        <>
                          <button
                            type="button"
                            disabled={env().active}
                            onClick={() => activate(env().id)}
                          >
                            {t("variables-activate")}
                          </button>
                          <button
                            type="button"
                            class="uf-danger"
                            onClick={() => removeEnvironment(env())}
                          >
                            {t("variables-delete-environment")}
                          </button>
                        </>
                      )}
                    </Show>
                  </div>
                  <table class="uf-kv uf-var-table">
                    <thead>
                      <tr>
                        <th scope="col">
                          <span class="uf-sr-only">{t("request-kv-enabled-column")}</span>
                        </th>
                        <th scope="col">{t("request-kv-name")}</th>
                        <th scope="col">{t("variables-initial")}</th>
                        <th scope="col">{t("variables-current")}</th>
                        <th scope="col">{t("variables-secret")}</th>
                        <th scope="col">{t("request-kv-description")}</th>
                        <th scope="col">
                          <span class="uf-sr-only">{t("request-kv-remove-column")}</span>
                        </th>
                      </tr>
                    </thead>
                    <tbody>
                      <Index each={vars()}>
                        {(row, index) => (
                          <tr>
                            <td>
                              <input
                                type="checkbox"
                                checked={row().enabled !== false}
                                aria-label={t("request-kv-enabled", {
                                  name: row().name || t("request-kv-unnamed"),
                                })}
                                onChange={(e) =>
                                  patchVar(index, { enabled: e.currentTarget.checked })
                                }
                              />
                            </td>
                            <td>
                              <input
                                type="text"
                                value={row().name ?? ""}
                                aria-label={t("request-kv-name")}
                                onInput={(e) => patchVar(index, { name: e.currentTarget.value })}
                              />
                            </td>
                            <td>
                              <input
                                type="text"
                                value={row().secret ? "" : (row().value ?? "")}
                                disabled={row().secret === true}
                                aria-label={t("variables-initial")}
                                placeholder={
                                  row().secret ? t("variables-secret-stored-in-keyring") : ""
                                }
                                onInput={(e) => patchVar(index, { value: e.currentTarget.value })}
                              />
                            </td>
                            <td>
                              <Show
                                when={row().secret}
                                fallback={
                                  <input
                                    type="text"
                                    value={currentOf(row())}
                                    aria-label={t("variables-current")}
                                    onChange={(e) =>
                                      applyCurrent("environment", row(), e.currentTarget.value)
                                    }
                                  />
                                }
                              >
                                <div class="uf-secret-cell">
                                  <input
                                    type={revealed()[index] ? "text" : "password"}
                                    value={secretValues()[index] ?? ""}
                                    aria-label={t("variables-secret-new-value")}
                                    placeholder={
                                      viewVar(row().name)?.defined
                                        ? t("variables-secret-defined")
                                        : t("variables-secret-missing")
                                    }
                                    onInput={(e) =>
                                      setSecretValues((values) => ({
                                        ...values,
                                        [index]: e.currentTarget.value,
                                      }))
                                    }
                                  />
                                  <button
                                    type="button"
                                    class="uf-link"
                                    aria-label={
                                      revealed()[index]
                                        ? t("variables-secret-hide")
                                        : t("variables-secret-show")
                                    }
                                    onClick={() =>
                                      setRevealed((values) => ({
                                        ...values,
                                        [index]: !values[index],
                                      }))
                                    }
                                  >
                                    {revealed()[index]
                                      ? t("variables-secret-hide")
                                      : t("variables-secret-show")}
                                  </button>
                                </div>
                              </Show>
                            </td>
                            <td>
                              <input
                                type="checkbox"
                                checked={row().secret === true}
                                aria-label={t("variables-secret")}
                                onChange={(e) =>
                                  patchVar(index, { secret: e.currentTarget.checked })
                                }
                              />
                            </td>
                            <td>
                              <input
                                type="text"
                                value={row().description ?? ""}
                                aria-label={t("request-kv-description")}
                                onInput={(e) =>
                                  patchVar(index, { description: e.currentTarget.value })
                                }
                              />
                            </td>
                            <td>
                              <button
                                type="button"
                                class="uf-icon-button"
                                aria-label={t("request-kv-remove")}
                                title={t("request-kv-remove")}
                                onClick={() => removeVar(index)}
                              >
                                <Icon name="action.delete" />
                              </button>
                            </td>
                          </tr>
                        )}
                      </Index>
                    </tbody>
                  </table>
                  <div class="uf-vars-actions">
                    <button type="button" class="uf-link" onClick={addVar}>
                      <Icon name="action.new" /> {t("variables-add")}
                    </button>
                    <button type="button" class="uf-primary" onClick={saveEnvironment}>
                      {t("variables-save-environment")}
                    </button>
                  </div>
                </div>
              </Match>
              <Match when={selected() === "collection"}>
                <h3>{t("variables-collection")}</h3>
                <p class="uf-muted">{t("variables-collection-hint")}</p>
                <table class="uf-kv uf-var-table">
                  <thead>
                    <tr>
                      <th scope="col">{t("request-kv-name")}</th>
                      <th scope="col">{t("variables-initial")}</th>
                      <th scope="col">{t("variables-current")}</th>
                    </tr>
                  </thead>
                  <tbody>
                    <For each={state()!.collection}>
                      {(variable) => (
                        <tr>
                          <td>{variable.name}</td>
                          <td>{variable.initial ?? ""}</td>
                          <td>
                            <input
                              type="text"
                              aria-label={t("variables-current")}
                              value={variable.current ?? ""}
                              onChange={(e) => {
                                const value = e.currentTarget.value;
                                run(async () => {
                                  const next = await transport.variableSetCurrent(
                                    props.collectionId,
                                    "collection",
                                    null,
                                    variable.name,
                                    value === "" ? null : value,
                                  );
                                  applyState(next);
                                });
                              }}
                            />
                          </td>
                        </tr>
                      )}
                    </For>
                  </tbody>
                </table>
              </Match>
              <Match when={selected() === "globals"}>
                <h3>{t("variables-globals")}</h3>
                <table class="uf-kv uf-var-table">
                  <thead>
                    <tr>
                      <th scope="col">{t("request-kv-name")}</th>
                      <th scope="col">{t("request-kv-value")}</th>
                      <th scope="col">{t("variables-secret")}</th>
                      <th scope="col">
                        <span class="uf-sr-only">{t("request-kv-remove-column")}</span>
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    <Index each={globalsDraft()}>
                      {(row, index) => (
                        <tr>
                          <td>
                            <input
                              type="text"
                              value={row().name}
                              aria-label={t("request-kv-name")}
                              onInput={(e) => patchGlobal(index, { name: e.currentTarget.value })}
                            />
                          </td>
                          <td>
                            <input
                              type={row().secret ? "password" : "text"}
                              value={row().value}
                              aria-label={t("request-kv-value")}
                              onInput={(e) => patchGlobal(index, { value: e.currentTarget.value })}
                            />
                          </td>
                          <td>
                            <input
                              type="checkbox"
                              checked={row().secret}
                              aria-label={t("variables-secret")}
                              onChange={(e) =>
                                patchGlobal(index, { secret: e.currentTarget.checked })
                              }
                            />
                          </td>
                          <td>
                            <button
                              type="button"
                              class="uf-icon-button"
                              aria-label={t("request-kv-remove")}
                              title={t("request-kv-remove")}
                              onClick={() =>
                                setGlobalsDraft((rows) => rows.filter((_, i) => i !== index))
                              }
                            >
                              <Icon name="action.delete" />
                            </button>
                          </td>
                        </tr>
                      )}
                    </Index>
                  </tbody>
                </table>
                <div class="uf-vars-actions">
                  <button
                    type="button"
                    class="uf-link"
                    onClick={() =>
                      setGlobalsDraft((rows) => [...rows, { name: "", value: "", secret: false }])
                    }
                  >
                    <Icon name="action.new" /> {t("variables-add-global")}
                  </button>
                  <button type="button" class="uf-primary" onClick={saveGlobals}>
                    {t("variables-save-globals")}
                  </button>
                </div>
              </Match>
              <Match when={selected() === "team"}>
                <h3>{t("team-title")}</h3>
                <p class="uf-muted">{t("team-hint")}</p>
                <Show when={team()} fallback={<p class="uf-muted">{t("variables-loading")}</p>}>
                  <p>{t("team-public-key-hint")}</p>
                  <p>
                    <code class="uf-team-key">{team()!.publicKey}</code>
                  </p>
                  <h4>{t("team-recipients")}</h4>
                  <Show
                    when={team()!.recipients.length > 0}
                    fallback={<p class="uf-muted">{t("team-no-recipients")}</p>}
                  >
                    <ul class="uf-team-recipients">
                      <For each={team()!.recipients}>
                        {(recipient) => (
                          <li>
                            <span>{recipient.name}</span>
                            <code>{recipient.publicKey}</code>
                            <button
                              type="button"
                              class="uf-link"
                              onClick={() => removeRecipient(recipient.publicKey)}
                            >
                              {t("team-remove-recipient")}
                            </button>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                  <div class="uf-team-add">
                    <label class="uf-request-field">
                      <span>{t("team-recipient-name")}</span>
                      <input
                        type="text"
                        value={teamName()}
                        onInput={(e) => setTeamName(e.currentTarget.value)}
                      />
                    </label>
                    <label class="uf-request-field">
                      <span>{t("team-recipient-key")}</span>
                      <input
                        type="text"
                        value={teamKey()}
                        spellcheck={false}
                        placeholder={t("team-recipient-key-placeholder")}
                        onInput={(e) => setTeamKey(e.currentTarget.value)}
                      />
                    </label>
                    <button type="button" class="uf-primary" onClick={addRecipient}>
                      {t("team-add-recipient")}
                    </button>
                  </div>
                  <h4>{t("team-files")}</h4>
                  <Show
                    when={team()!.files.length > 0}
                    fallback={<p class="uf-muted">{t("team-no-files")}</p>}
                  >
                    <ul class="uf-team-files">
                      <For each={team()!.files}>
                        {(file) => (
                          <li>
                            <code>{file}</code>
                          </li>
                        )}
                      </For>
                    </ul>
                  </Show>
                </Show>
              </Match>
            </Switch>
          </div>
        </div>
      </Show>
      <div class="uf-dialog-actions">
        <button type="button" onClick={props.onClose}>
          {t("collection-cancel")}
        </button>
      </div>
    </Dialog>
  );
}
