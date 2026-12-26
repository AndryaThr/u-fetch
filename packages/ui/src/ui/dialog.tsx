import * as Radix from "@radix-ui/react-dialog";
import { useState, type ReactNode } from "react";
import { cn } from "./cn";

/** Où rendre le focus à la fermeture de chaque dialogue ouvert, par ordre de préférence. */
const returnTargets = new WeakMap<Element, readonly HTMLElement[]>();

/**
 * Élément actif à l'ouverture. S'il disparaît avec son menu ou son dialogue (la
 * palette), le focus reviendra à ce qui les avait ouverts.
 */
function currentTargets(): readonly HTMLElement[] {
  const active = document.activeElement;
  if (!(active instanceof HTMLElement)) return [];
  const menu = active.closest('[role="menu"]')?.getAttribute("aria-labelledby");
  const trigger = menu ? document.getElementById(menu) : null;
  if (trigger) return [active, trigger];
  const dialog = active.closest('[role="dialog"]');
  return [active, ...((dialog && returnTargets.get(dialog)) ?? [])];
}

/** Dialogue modal : focus piégé puis rendu à l'élément d'origine (Radix). */
export function Dialog({
  title,
  hideTitle = false,
  onClose,
  className,
  children,
}: {
  title: string;
  /** Titre réservé aux lecteurs d'écran. */
  hideTitle?: boolean;
  onClose(): void;
  className?: string;
  children: ReactNode;
}) {
  // Lu au premier rendu, avant que le contenu ne prenne le focus.
  const [targets] = useState(currentTargets);
  return (
    <Radix.Root open onOpenChange={(open) => !open && onClose()}>
      <Radix.Portal>
        <Radix.Overlay className="uf-anim-appear fixed inset-0 z-40 bg-backdrop" />
        <Radix.Content
          data-zone="ui"
          aria-describedby={undefined}
          ref={(content) => {
            if (content) returnTargets.set(content, targets);
          }}
          // Échap dans un bandeau d'erreur ferme le bandeau, pas le dialogue.
          onEscapeKeyDown={(event) => {
            if (document.activeElement?.closest("[data-notice]")) event.preventDefault();
          }}
          // Sans `Radix.Trigger`, Radix ne sait pas à qui rendre le focus.
          onCloseAutoFocus={(event) => {
            event.preventDefault();
            // L'action qui a fermé le dialogue a pu déjà placer le focus (recherche).
            if (document.activeElement && document.activeElement !== document.body) return;
            targets.find((target) => target.isConnected)?.focus();
          }}
          className={cn(
            "uf-anim-rise fixed top-[15vh] left-1/2 z-50 flex max-h-[70vh] w-[min(520px,90vw)] -translate-x-1/2 flex-col gap-3 rounded-md border border-border bg-bg p-4 text-fg shadow-raised",
            className,
          )}
        >
          <Radix.Title className={hideTitle ? "sr-only" : "text-[1.15em] font-semibold"}>
            {title}
          </Radix.Title>
          {children}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export function DialogActions({ children }: { children: ReactNode }) {
  return <div className="flex justify-end gap-2 pt-1">{children}</div>;
}
