import type { CSSProperties } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";
import { Choices } from "../ui/choice";
import type { Mode, Scheme } from "./apply";
import { colorsOf, schemeGroups } from "./themes";

const MODES: Mode[] = ["light", "dark"];
const DOTS = ["accent", "success", "warning", "danger", "method.post", "syntax.string"];

/** Choix d'un schéma : chaque carte montre les couleurs de ses versions claire et sombre. */
export function SchemePicker({
  value,
  label,
  describedBy,
  onChange,
}: {
  value: string;
  label: string;
  describedBy?: string;
  onChange(id: string): void;
}) {
  const { themes } = useApp();
  const list = useSignal(themes.list);
  const custom = useSignal(themes.custom);
  return (
    <Choices
      label={label}
      describedBy={describedBy}
      name="uf-color-scheme"
      value={value}
      className="grid grid-cols-[repeat(auto-fill,minmax(150px,1fr))] gap-2.5"
      itemClassName="flex-col items-stretch gap-1.5 p-1.5"
      options={schemeGroups(list).map((group) => ({
        value: group.id,
        label: group.name,
        content: (
          <span aria-hidden className="flex h-16 overflow-hidden rounded-sm border border-input">
            {MODES.map((mode) => {
              const colors = colorsOf(group.files[mode], custom);
              return colors && <Half key={mode} colors={colors} />;
            })}
          </span>
        ),
      }))}
      onChange={onChange}
    />
  );
}

function Half({ colors }: { colors: Scheme }) {
  const fill = (token: string): CSSProperties => ({ background: colors[token] });
  return (
    <span className="flex flex-1 flex-col justify-between p-1.5" style={fill("bg")}>
      <span className="flex items-center gap-1">
        <span className="h-1.5 flex-1 rounded-full" style={fill("fg")} />
        <span className="h-1.5 w-1/4 rounded-full" style={fill("fg-muted")} />
      </span>
      <span className="h-3 rounded-sm" style={fill("bg-selected")} />
      <span className="flex justify-between">
        {DOTS.map((token) => (
          <span key={token} className="size-2 rounded-full" style={fill(token)} />
        ))}
      </span>
    </span>
  );
}
