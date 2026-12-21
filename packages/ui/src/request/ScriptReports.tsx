import { createMemo, createSignal, For, Show } from "solid-js";
import type { ScriptReport } from "../bindings";
import { useApp } from "../context";

/** Onglet Tests : résultats de `pm.test`, erreurs de script avec provenance. */
export function ScriptTests(props: { reports: readonly ScriptReport[] }) {
  const { t } = useApp().i18n;
  const tests = createMemo(() => props.reports.flatMap((report) => report.tests));
  const failures = createMemo(() => props.reports.flatMap((report) => report.errors));
  const outcome = (test: { passed: boolean; skipped?: boolean }) =>
    test.skipped ? "skip" : test.passed ? "pass" : "fail";

  return (
    <div class="uf-script-tests">
      <Show
        when={tests().length > 0 || failures().length > 0}
        fallback={<p class="uf-muted">{t("viewer-tests-empty")}</p>}
      >
        <ul class="uf-script-test-list">
          <For each={tests()}>
            {(test) => (
              <li class={`uf-script-test uf-script-test-${outcome(test)}`}>
                <span class="uf-script-test-status">{t(`viewer-test-${outcome(test)}`)}</span>
                <span class="uf-script-test-name">{test.name}</span>
                <Show when={test.error}>
                  {(message) => <span class="uf-script-test-error">{message()}</span>}
                </Show>
                <Show when={test.line !== undefined && test.line !== null}>
                  <span class="uf-muted">{t("viewer-test-line", { line: test.line ?? 0 })}</span>
                </Show>
              </li>
            )}
          </For>
          <For each={failures()}>
            {(failure) => (
              <li class="uf-script-test uf-script-test-fail">
                <span class="uf-script-test-status">{t("viewer-test-fail")}</span>
                <span class="uf-script-test-name">{failure.message}</span>
                <Show when={failure.origin !== ""}>
                  <span class="uf-muted">
                    {failure.origin}
                    {failure.line === undefined ? "" : `:${failure.line}`}
                  </span>
                </Show>
              </li>
            )}
          </For>
        </ul>
      </Show>
    </div>
  );
}

interface ConsoleRow {
  kind: string;
  level: string;
  text: string;
  line?: number;
}

const FILTERS = ["all", "log", "warn", "error", "network"] as const;

/** Onglet Console : journaux, erreurs de script, échanges de `pm.sendRequest`. */
export function ScriptConsole(props: { reports: readonly ScriptReport[] }) {
  const { t } = useApp().i18n;
  const [filter, setFilter] = createSignal<(typeof FILTERS)[number]>("all");
  const [query, setQuery] = createSignal("");
  const rows = createMemo<ConsoleRow[]>(() => {
    const out: ConsoleRow[] = [];
    for (const report of props.reports) {
      for (const log of report.logs) {
        const level = log.level.toLowerCase();
        out.push({ kind: level === "warning" ? "warn" : level, level, text: log.message });
      }
      for (const failure of report.errors) {
        out.push({
          kind: "error",
          level: "error",
          text: failure.message,
          line: failure.line ?? undefined,
        });
      }
      for (const sent of report.sent) {
        const text = sent.error
          ? t("viewer-console-network-error", {
              method: sent.method,
              url: sent.url,
              error: sent.error,
            })
          : t("viewer-console-network-ok", {
              method: sent.method,
              url: sent.url,
              code: sent.code ?? 0,
            });
        out.push({ kind: "network", level: "network", text });
      }
    }
    return out;
  });
  const visible = createMemo(() => {
    const wanted = query().trim().toLowerCase();
    return rows().filter(
      (row) =>
        (filter() === "all" || row.kind === filter()) &&
        (wanted === "" || row.text.toLowerCase().includes(wanted)),
    );
  });

  return (
    <div class="uf-script-console">
      <div class="uf-viewer-tools">
        <label>
          <span>{t("viewer-console-filter")}</span>
          <select
            value={filter()}
            onChange={(event) => setFilter(event.currentTarget.value as (typeof FILTERS)[number])}
          >
            <For each={FILTERS}>
              {(kind) => <option value={kind}>{t(`viewer-console-filter-${kind}`)}</option>}
            </For>
          </select>
        </label>
        <label>
          <span>{t("viewer-console-search")}</span>
          <input
            type="search"
            value={query()}
            onInput={(event) => setQuery(event.currentTarget.value)}
          />
        </label>
      </div>
      <Show
        when={visible().length > 0}
        fallback={<p class="uf-muted">{t("viewer-console-empty")}</p>}
      >
        <ol class="uf-console-list">
          <For each={visible()}>
            {(row) => (
              <li class={`uf-console-row uf-console-${row.kind}`}>
                <span class="uf-console-level">{row.level}</span>
                <span class="uf-console-text">{row.text}</span>
                <Show when={row.line !== undefined}>
                  <span class="uf-muted">{t("viewer-test-line", { line: row.line ?? 0 })}</span>
                </Show>
              </li>
            )}
          </For>
        </ol>
      </Show>
    </div>
  );
}
