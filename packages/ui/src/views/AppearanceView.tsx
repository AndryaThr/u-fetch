import { For, Show } from "solid-js";
import { useApp } from "../context";
import { LANGUAGES, type Language } from "../i18n";
import type { Density } from "../uiState";
import {
  EMBEDDED_FONTS,
  MAX_LINE,
  MAX_SIZE,
  MIN_LINE,
  MIN_SIZE,
  ZONES,
  type Zone,
} from "../theme/fonts";

const WEIGHTS = [300, 400, 500, 600, 700];

/**
 * Apparence : police de chaque zone, densité, langue. Effet immédiat ; la
 * persistance et l'écran de paramètres complet arrivent au plan 09.
 */
export function AppearanceView(props: { density: Density; onDensity(density: Density): void }) {
  const { i18n, fonts, systemFonts } = useApp();
  const { t } = i18n;
  const embedded: readonly string[] = [...EMBEDDED_FONTS.sans, ...EMBEDDED_FONTS.mono];
  const installed = () => systemFonts().filter((f) => !embedded.includes(f));

  const ZoneSettings = (zoneProps: { zone: Zone }) => {
    const zone = zoneProps.zone;
    const font = () => fonts.get(zone);
    const id = (field: string) => `uf-font-${zone}-${field}`;
    return (
      <fieldset class="uf-zone">
        <legend>{t(`fonts-zone-${zone}`)}</legend>
        <div class="uf-field">
          <label for={id("family")}>{t("fonts-family")}</label>
          <select
            id={id("family")}
            value={font().family}
            onChange={(e) => fonts.set(zone, { family: e.currentTarget.value })}
          >
            <optgroup label={t("fonts-embedded")}>
              <For each={embedded}>{(family) => <option value={family}>{family}</option>}</For>
            </optgroup>
            <Show when={installed().length > 0}>
              <optgroup label={t("fonts-system")}>
                <For each={installed()}>{(family) => <option value={family}>{family}</option>}</For>
              </optgroup>
            </Show>
          </select>
        </div>
        <div class="uf-field">
          <label for={id("size")}>{t("fonts-size")}</label>
          <input
            id={id("size")}
            type="number"
            min={MIN_SIZE}
            max={MAX_SIZE}
            value={font().size}
            onInput={(e) => {
              const size = e.currentTarget.valueAsNumber;
              if (Number.isFinite(size)) fonts.set(zone, { size });
            }}
          />
        </div>
        <div class="uf-field">
          <label for={id("line")}>{t("fonts-line")}</label>
          <input
            id={id("line")}
            type="number"
            min={MIN_LINE}
            max={MAX_LINE}
            step="0.1"
            value={font().line}
            onInput={(e) => {
              const line = e.currentTarget.valueAsNumber;
              if (Number.isFinite(line)) fonts.set(zone, { line });
            }}
          />
        </div>
        <div class="uf-field">
          <label for={id("weight")}>{t("fonts-weight")}</label>
          <select
            id={id("weight")}
            value={font().weight}
            onChange={(e) => fonts.set(zone, { weight: Number(e.currentTarget.value) })}
          >
            <For each={WEIGHTS}>{(weight) => <option value={weight}>{weight}</option>}</For>
          </select>
        </div>
        <div class="uf-field uf-field-inline">
          <input
            id={id("ligatures")}
            type="checkbox"
            checked={font().ligatures}
            onChange={(e) => fonts.set(zone, { ligatures: e.currentTarget.checked })}
          />
          <label for={id("ligatures")}>{t("fonts-ligatures")}</label>
        </div>
        <button type="button" onClick={() => fonts.reset(zone)}>
          {t("fonts-reset")}
        </button>
        <Show when={fonts.missing(zone)}>
          <p class="uf-warning" role="status">
            {t("fonts-missing", { family: font().family })}
          </p>
        </Show>
        {/* Échantillon focalisable : Ctrl+molette ou Ctrl +/- zoome cette zone. */}
        <p class="uf-sample" data-zone={zone} tabIndex={0}>
          {t("fonts-sample")}
        </p>
      </fieldset>
    );
  };

  return (
    <div class="uf-view">
      <h1>{t("tab-appearance")}</h1>
      <p class="uf-muted">{t("fonts-zoom-hint")}</p>
      <div class="uf-zones">
        <For each={ZONES}>{(zone) => <ZoneSettings zone={zone} />}</For>
      </div>
      <fieldset class="uf-zone">
        <legend>{t("density-label")}</legend>
        <For each={["compact", "comfortable"] as const}>
          {(density) => (
            <div class="uf-field uf-field-inline">
              <input
                id={`uf-density-${density}`}
                type="radio"
                name="uf-density"
                checked={props.density === density}
                onChange={() => props.onDensity(density)}
              />
              <label for={`uf-density-${density}`}>{t(`density-${density}`)}</label>
            </div>
          )}
        </For>
      </fieldset>
      <div class="uf-field">
        <label for="uf-language">{t("language-label")}</label>
        <select
          id="uf-language"
          value={i18n.language()}
          onChange={(e) => i18n.setLanguage(e.currentTarget.value as Language)}
        >
          <For each={LANGUAGES}>
            {(lang) => <option value={lang}>{t(`language-${lang}`)}</option>}
          </For>
        </select>
      </div>
    </div>
  );
}
