import { createSignal, For, Show, type JSX } from "solid-js";
import type { JsonValue } from "../bindings";
import { useApp } from "../context";

export type AssertionChoice = "equal" | "type" | "exists" | "regex" | "length";

const CHOICES: readonly AssertionChoice[] = ["equal", "type", "exists", "regex", "length"];

function childPath(parent: string, key: string | number): string {
  if (typeof key === "number") return `${parent}[${key}]`;
  if (/^[A-Za-z_$][\w$]*$/.test(key)) return `${parent}.${key}`;
  return `${parent}[${JSON.stringify(key)}]`;
}

function typeOf(value: unknown): string {
  if (value === null) return "null";
  if (Array.isArray(value)) return "array";
  return typeof value;
}

function lengthOf(value: unknown): number {
  if (typeof value === "string" || Array.isArray(value)) return value.length;
  if (value && typeof value === "object") return Object.keys(value).length;
  return String(value).length;
}

function regexOf(value: unknown): string {
  const text = typeof value === "string" ? value : JSON.stringify(value);
  return `^${text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}$`;
}

interface MenuTarget {
  x: number;
  y: number;
  path: string;
  value: unknown;
}

/** Arbre JSON compact : clic droit sur une valeur pour générer une assertion (plan 27). */
export function JsonTree(props: {
  value: unknown;
  onAssertion?: (kind: AssertionChoice, path: string, value: JsonValue) => void;
}) {
  const { t } = useApp().i18n;
  const [menu, setMenu] = createSignal<MenuTarget>();

  const choose = (kind: AssertionChoice) => {
    const target = menu();
    if (!target || !props.onAssertion) return;
    let value: unknown = target.value;
    if (kind === "type") value = typeOf(target.value);
    else if (kind === "length") value = lengthOf(target.value);
    else if (kind === "regex") value = regexOf(target.value);
    else if (kind === "exists") value = null;
    props.onAssertion(kind, target.path, value as JsonValue);
    setMenu(undefined);
  };
  const openMenu = (event: MouseEvent, path: string, value: unknown) => {
    if (!props.onAssertion) return;
    event.preventDefault();
    event.stopPropagation();
    setMenu({ x: event.clientX, y: event.clientY, path, value });
  };

  const node = (
    value: unknown,
    path: string,
    depth: number,
    label?: string,
    last = true,
  ): JSX.Element => {
    const indent = { "padding-left": `${depth * 16}px` };
    const prefix = label === undefined ? "" : `${JSON.stringify(label)}: `;
    const comma = last ? "" : ",";
    if (Array.isArray(value)) {
      return (
        <>
          <div class="uf-json-line" style={indent}>
            <span onContextMenu={(event) => openMenu(event, path, value)}>{prefix}[</span>
          </div>
          <For each={value}>
            {(item, index) =>
              node(
                item,
                childPath(path, index()),
                depth + 1,
                undefined,
                index() === value.length - 1,
              )
            }
          </For>
          <div class="uf-json-line" style={indent}>
            <span onContextMenu={(event) => openMenu(event, path, value)}>]{comma}</span>
          </div>
        </>
      );
    }
    if (value !== null && typeof value === "object") {
      const entries = Object.entries(value as Record<string, unknown>);
      return (
        <>
          <div class="uf-json-line" style={indent}>
            <span onContextMenu={(event) => openMenu(event, path, value)}>
              {prefix}
              {`{`}
            </span>
          </div>
          <For each={entries}>
            {([key, item], index) =>
              node(item, childPath(path, key), depth + 1, key, index() === entries.length - 1)
            }
          </For>
          <div class="uf-json-line" style={indent}>
            <span onContextMenu={(event) => openMenu(event, path, value)}>
              {`}`}
              {comma}
            </span>
          </div>
        </>
      );
    }
    return (
      <div class="uf-json-line" style={indent}>
        <span onContextMenu={(event) => openMenu(event, path, value)}>
          {prefix}
          {JSON.stringify(value)}
          {comma}
        </span>
      </div>
    );
  };

  return (
    <div class="uf-json-tree" role="group" aria-label={t("viewer-json-tree")}>
      {node(props.value, "$", 0)}
      <Show when={menu()}>
        <div class="uf-assertion-backdrop" onClick={() => setMenu(undefined)} />
        <div
          class="uf-assertion-menu"
          role="menu"
          aria-label={t("assertion-menu-label")}
          style={{ left: `${menu()!.x}px`, top: `${menu()!.y}px` }}
        >
          <For each={CHOICES}>
            {(kind) => (
              <button type="button" role="menuitem" onClick={() => choose(kind)}>
                {t(`assertion-menu-${kind}`)}
              </button>
            )}
          </For>
        </div>
      </Show>
    </div>
  );
}
