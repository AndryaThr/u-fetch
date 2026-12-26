import * as Popover from "@radix-ui/react-popover";
import { useEffect, useRef, useState } from "react";
import { HexAlphaColorPicker, HexColorPicker } from "react-colorful";
import { useApp } from "../context";
import { Icon } from "../icons";
import { cn } from "./cn";
import { Input } from "./field";

const HEX = /^#[0-9a-f]{6}$/i;
const HEX_ALPHA = /^#[0-9a-f]{8}$/i;
/** Écrire à chaque pixel parcouru par le pointeur chargerait le disque et l'affichage. */
const SETTLE = 80;
/** Couleurs proposées par défaut : accent, collections, environnements. */
const PRESETS = [
  "#2563eb",
  "#0891b2",
  "#0d9488",
  "#16a34a",
  "#ca8a04",
  "#ea580c",
  "#dc2626",
  "#db2777",
  "#9333ea",
  "#6366f1",
  "#64748b",
];

/**
 * Choix d'une couleur (plan 78) : pastille et valeur ; un clic ouvre la palette, avec
 * les couleurs proposées. Seul sélecteur de couleur de l'application.
 */
export function ColorPicker({
  id,
  label,
  inputLabel = label,
  describedBy,
  value,
  fallback = "#808080",
  presets = PRESETS,
  disabled = false,
  className,
  onChange,
}: {
  id?: string;
  /** Nom du bouton qui ouvre la palette. */
  label: string;
  inputLabel?: string;
  describedBy?: string;
  /** Vide : aucune couleur choisie, `fallback` est montrée. */
  value: string;
  fallback?: string;
  presets?: readonly string[];
  disabled?: boolean;
  className?: string;
  onChange(value: string): void;
}) {
  const { t } = useApp().i18n;
  const [text, setText] = useState(value);
  const [seen, setSeen] = useState(value);
  // La valeur a changé ailleurs : la reprendre.
  if (value !== seen) {
    setSeen(value);
    setText(value);
  }
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);

  const alpha = HEX_ALPHA.test(value) || HEX_ALPHA.test(fallback);
  const valid = (color: string) => HEX.test(color) || (alpha && HEX_ALPHA.test(color));
  // Un fichier écrit à la main peut nommer sa couleur (`red`) : elle est montrée telle quelle.
  const named = text !== "" && text === value && !valid(text);
  const shown = valid(text) || named ? text : valid(value) ? value : fallback;
  const wrong = text !== "" && !valid(text) && !named;
  const pick = (color: string, wait = 0) => {
    setText(color);
    clearTimeout(timer.current);
    if (!valid(color)) return;
    timer.current = setTimeout(() => {
      setSeen(color);
      onChange(color);
    }, wait);
  };
  const Picker = alpha ? HexAlphaColorPicker : HexColorPicker;
  const swatches = [...new Set(presets.filter(valid).map((color) => color.toLowerCase()))];

  return (
    <div className={cn("flex items-center gap-2", className)}>
      <Popover.Root>
        <Popover.Trigger asChild>
          <button
            type="button"
            disabled={disabled}
            aria-label={label}
            title={label}
            className="size-control shrink-0 cursor-pointer rounded-md border border-input p-1 disabled:cursor-default"
          >
            <span className="block size-full rounded-sm" style={{ background: shown }} />
          </button>
        </Popover.Trigger>
        <Popover.Portal>
          <Popover.Content
            data-zone="ui"
            align="start"
            sideOffset={6}
            aria-label={label}
            className="uf-anim-drop z-50 flex w-60 flex-col gap-3 rounded-md border border-border bg-bg-raised p-3 text-fg shadow-raised"
          >
            <Picker
              className="uf-colorful"
              color={named ? fallback : shown}
              onChange={(color) => pick(color, SETTLE)}
            />
            <div className="flex items-center gap-2">
              <span
                className="size-control shrink-0 rounded-md border border-input"
                style={{ background: shown }}
              />
              <code className="font-editor select-text">{shown}</code>
            </div>
            {swatches.length > 0 && (
              <div
                role="group"
                aria-label={t("color-presets")}
                className="grid grid-cols-8 gap-1.5"
              >
                {swatches.map((color) => (
                  <button
                    key={color}
                    type="button"
                    aria-label={color}
                    title={color}
                    aria-pressed={color === shown.toLowerCase()}
                    className="aspect-square cursor-pointer rounded-sm border border-input aria-pressed:ring-2 aria-pressed:ring-accent"
                    style={{ background: color }}
                    onClick={() => pick(color)}
                  />
                ))}
              </div>
            )}
          </Popover.Content>
        </Popover.Portal>
      </Popover.Root>
      <Input
        id={id}
        className="w-28 font-editor"
        aria-label={id ? undefined : inputLabel}
        aria-describedby={describedBy}
        aria-invalid={wrong}
        placeholder={fallback}
        value={text}
        disabled={disabled}
        onChange={(e) => pick(e.target.value.trim())}
      />
      {wrong && <Icon name="status.error" label={t("color-invalid")} className="text-danger" />}
    </div>
  );
}
