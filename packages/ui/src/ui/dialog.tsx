import * as Radix from "@radix-ui/react-dialog";
import type { ReactNode } from "react";
import { cn } from "./cn";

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
  return (
    <Radix.Root open onOpenChange={(open) => !open && onClose()}>
      <Radix.Portal>
        <Radix.Overlay className="fixed inset-0 z-40 bg-backdrop" />
        <Radix.Content
          data-zone="ui"
          aria-describedby={undefined}
          className={cn(
            "fixed top-[15vh] left-1/2 z-50 flex max-h-[70vh] w-[min(520px,90vw)] -translate-x-1/2 flex-col gap-3 rounded-lg border border-border bg-bg-raised p-4 text-fg shadow-raised",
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
