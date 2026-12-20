import { createUniqueId, onCleanup, onMount, type JSX } from "solid-js";

const FOCUSABLE =
  'input:not([disabled]), select:not([disabled]), textarea:not([disabled]), button:not([disabled]), [tabindex]:not([tabindex="-1"])';

/**
 * Boîte de dialogue modale : focus sur le premier champ, piégé à l'intérieur,
 * rendu à l'élément d'origine à la fermeture ; `Échap` ferme sauf si `busy`.
 */
export function Dialog(props: {
  title: string;
  onClose(): void;
  busy?: boolean;
  class?: string;
  children: JSX.Element;
}) {
  const id = createUniqueId();
  const previous = document.activeElement as HTMLElement | null;
  let box: HTMLDivElement | undefined;
  onMount(() => box?.querySelector<HTMLElement>(FOCUSABLE)?.focus());
  onCleanup(() => previous?.focus?.());

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.stopPropagation();
      if (!props.busy) props.onClose();
    } else if (e.key === "Tab" && box) {
      const items = Array.from(box.querySelectorAll<HTMLElement>(FOCUSABLE));
      const first = items[0];
      const last = items.at(-1);
      if (e.shiftKey && document.activeElement === first) {
        e.preventDefault();
        last?.focus();
      } else if (!e.shiftKey && document.activeElement === last) {
        e.preventDefault();
        first?.focus();
      }
    }
  };

  return (
    <div class="uf-backdrop">
      <div
        ref={(el) => (box = el)}
        class={`uf-dialog${props.class ? ` ${props.class}` : ""}`}
        role="dialog"
        aria-modal="true"
        aria-labelledby={id}
        aria-busy={props.busy ? "true" : undefined}
        onKeyDown={onKeyDown}
      >
        <h2 id={id}>{props.title}</h2>
        {props.children}
      </div>
    </div>
  );
}
