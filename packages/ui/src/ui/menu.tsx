import * as Radix from "@radix-ui/react-dropdown-menu";
import type { ComponentProps, ReactNode } from "react";
import { Icon } from "../icons";
import { cn } from "./cn";

export const MENU =
  "uf-anim-drop z-50 min-w-44 rounded-md border border-border bg-bg-raised p-1 text-fg shadow-raised";
export const MENU_ITEM =
  "flex h-row cursor-pointer items-center gap-2 rounded-sm px-2 outline-none data-disabled:cursor-default data-disabled:opacity-50 data-highlighted:bg-bg-hover";

/**
 * Menu déroulant ; `open` / `onOpenChange` pour l'ouvrir au clavier depuis ailleurs,
 * et `returnFocus` pour rendre alors le focus ailleurs qu'au déclencheur.
 */
export function Menu({
  trigger,
  children,
  returnFocus,
  ...props
}: { trigger: ReactNode; returnFocus?(): void } & ComponentProps<typeof Radix.Root>) {
  return (
    <Radix.Root {...props}>
      <Radix.Trigger asChild>{trigger}</Radix.Trigger>
      <Radix.Portal>
        <Radix.Content
          data-zone="ui"
          align="start"
          sideOffset={4}
          onCloseAutoFocus={(event) => {
            if (!returnFocus) return;
            event.preventDefault();
            returnFocus();
          }}
          className={MENU}
        >
          {children}
        </Radix.Content>
      </Radix.Portal>
    </Radix.Root>
  );
}

export function MenuItem({ className, ...props }: ComponentProps<typeof Radix.Item>) {
  return <Radix.Item className={cn(MENU_ITEM, className)} {...props} />;
}

const MARK = "flex size-icon shrink-0 items-center justify-center text-accent";

/** Option à cocher ; le menu reste ouvert, pour en régler plusieurs. */
export function MenuCheck({
  children,
  ...props
}: Omit<ComponentProps<typeof Radix.CheckboxItem>, "onSelect" | "className">) {
  return (
    <Radix.CheckboxItem className={MENU_ITEM} onSelect={(e) => e.preventDefault()} {...props}>
      <span className={MARK}>
        <Radix.ItemIndicator>
          <Icon name="status.done" />
        </Radix.ItemIndicator>
      </span>
      {children}
    </Radix.CheckboxItem>
  );
}

/** Choix exclusif parmi quelques options, sous un titre. */
export function MenuChoice<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: readonly (readonly [value: T, label: string])[];
  onChange(value: T): void;
}) {
  return (
    <Radix.RadioGroup value={value} onValueChange={(next) => onChange(next as T)}>
      <Radix.Label className="px-2 py-1 text-[0.85em] text-fg-muted">{label}</Radix.Label>
      {options.map(([option, text]) => (
        <Radix.RadioItem
          key={option}
          value={option}
          className={MENU_ITEM}
          onSelect={(e) => e.preventDefault()}
        >
          <span className={MARK}>
            <Radix.ItemIndicator>
              <Icon name="status.done" />
            </Radix.ItemIndicator>
          </span>
          {text}
        </Radix.RadioItem>
      ))}
    </Radix.RadioGroup>
  );
}

export const MenuSeparator = () => <Radix.Separator className="my-1 h-px bg-border" />;
