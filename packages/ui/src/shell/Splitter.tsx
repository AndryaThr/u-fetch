/**
 * Séparateur redimensionnable (motif ARIA `separator` focalisable) : glisser à
 * la souris, flèches au clavier (Maj : grands pas), Début/Fin pour les bornes.
 * `vertical` : barre verticale qui règle une largeur.
 */
export function Splitter(props: {
  size: number;
  min: number;
  max: number;
  orientation: "vertical" | "horizontal";
  label: string;
  onResize(size: number): void;
}) {
  const clamp = (size: number) => Math.round(Math.min(props.max, Math.max(props.min, size)));
  const vertical = () => props.orientation === "vertical";

  const onPointerDown = (e: PointerEvent) => {
    const handle = e.currentTarget as HTMLElement;
    handle.setPointerCapture?.(e.pointerId);
    const start = vertical() ? e.clientX : e.clientY;
    const initial = props.size;
    const move = (m: PointerEvent) =>
      props.onResize(clamp(initial + (vertical() ? m.clientX : m.clientY) - start));
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    const step = e.shiftKey ? 64 : 16;
    const [less, more] = vertical() ? ["ArrowLeft", "ArrowRight"] : ["ArrowUp", "ArrowDown"];
    let size: number;
    if (e.key === less) size = props.size - step;
    else if (e.key === more) size = props.size + step;
    else if (e.key === "Home") size = props.min;
    else if (e.key === "End") size = props.max;
    else return;
    e.preventDefault();
    props.onResize(clamp(size));
  };

  return (
    <div
      class="uf-splitter"
      classList={{ "uf-splitter-vertical": vertical() }}
      role="separator"
      tabIndex={0}
      aria-orientation={props.orientation}
      aria-label={props.label}
      aria-valuenow={props.size}
      aria-valuemin={props.min}
      aria-valuemax={props.max}
      onPointerDown={onPointerDown}
      onKeyDown={onKeyDown}
    />
  );
}
