import * as Popover from "@radix-ui/react-popover";
import {
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ComponentProps,
  type KeyboardEvent,
} from "react";
import { useApp } from "../context";
import { Icon, type IconName } from "../icons";
import { cn } from "../ui/cn";
import { MENU } from "../ui/menu";
import { tokensOf, type VariableState } from "./lookup";
import { NEUTRAL, useVariables, useVariableScope, type KnownVariables } from "./scope";

/** L'état se lit aussi sans la couleur. */
export const STATE_ICONS: Record<VariableState, IconName> = {
  defined: "env.manage",
  secret: "app.tokens",
  dynamic: "variable.dynamic",
  undefined: "status.error",
};

/** Saisie en cours après `{{` : début du nom, et ce qui en est tapé. */
function typedName(input: HTMLInputElement): { from: number; text: string } | undefined {
  const caret = input.selectionStart;
  if (caret === null || caret !== input.selectionEnd) return undefined;
  const match = /\{\{([^{}\s]*)$/.exec(input.value.slice(0, caret));
  return match ? { from: caret - match[1]!.length, text: match[1]! } : undefined;
}

/** Écrit dans un champ contrôlé par React comme le ferait une frappe. */
function write(input: HTMLInputElement, value: string, caret: number) {
  Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!.call(input, value);
  input.setSelectionRange(caret, caret);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

type Props = Omit<ComponentProps<"input">, "value"> & {
  value: string;
  /** Classes du champ lui-même ; `className` vaut pour son cadre. */
  inputClassName?: string;
};

/**
 * Champ d'une ligne dont les `{{variables}}` sont des pastilles au repos ; au focus, le
 * texte exact revient, et `{{` propose les variables connues. La valeur ne change jamais.
 * Hors d'un élément de collection, les pastilles n'ont que leur nom.
 */
export function TemplateInput(props: Props) {
  const scope = useVariableScope();
  return scope ? (
    <ScopedInput {...props} scope={scope} />
  ) : (
    <PillInput {...props} variables={NEUTRAL} />
  );
}

function ScopedInput({
  scope,
  ...props
}: Props & { scope: NonNullable<ReturnType<typeof useVariableScope>> }) {
  const variables = useVariables(scope.collectionId, scope.path, props.value, scope.runtime);
  return <PillInput {...props} variables={variables} />;
}

function PillInput({
  variables,
  className,
  inputClassName,
  value,
  onFocus,
  onBlur,
  onKeyDown,
  onChange,
  type = "text",
  ...props
}: Props & { variables: KnownVariables }) {
  const { t } = useApp().i18n;
  const input = useRef<HTMLInputElement>(null);
  const [focused, setFocused] = useState(false);
  const [typed, setTyped] = useState<ReturnType<typeof typedName>>();
  const [active, setActive] = useState(0);
  const listId = useId();
  const tokens = value.includes("{{") ? tokensOf(value) : [];
  // Une valeur masquée ne se montre que si elle n'est qu'un nom de variable.
  const masked =
    type === "password" &&
    !(tokens.length === 1 && tokens[0]!.end - tokens[0]!.start === value.length);
  const resting = !focused && !masked && tokens.length > 0;

  const wanted = typed?.text.toLowerCase();
  const matches =
    wanted === undefined
      ? []
      : variables.names.filter((name) => name.toLowerCase().includes(wanted)).slice(0, 50);
  const open = focused && matches.length > 0;
  const pick = (name: string) => {
    const field = input.current;
    if (!field || !typed) return;
    const end = typed.from + typed.text.length;
    const closed = value.slice(end).startsWith("}}");
    write(
      field,
      `${value.slice(0, typed.from)}${name}}}${value.slice(closed ? end + 2 : end)}`,
      typed.from + name.length + 2,
    );
    setTyped(undefined);
  };
  const keys = (e: KeyboardEvent<HTMLInputElement>) => {
    if (open) {
      const step = { ArrowDown: 1, ArrowUp: -1 }[e.key];
      const chosen = matches[active] ?? matches[0]!;
      if (step) setActive((active + step + matches.length) % matches.length);
      else if ((e.key === "Enter" || e.key === "Tab") && !e.ctrlKey && !e.shiftKey) pick(chosen);
      else if (e.key === "Escape") setTyped(undefined);
      else return onKeyDown?.(e);
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    onKeyDown?.(e);
  };

  return (
    <Popover.Root open={open}>
      <Popover.Anchor asChild>
        <span className={cn("relative flex", className)}>
          <input
            ref={input}
            type={masked ? "password" : "text"}
            spellCheck={false}
            autoComplete="off"
            aria-autocomplete={variables === NEUTRAL ? undefined : "list"}
            aria-controls={open ? listId : undefined}
            aria-activedescendant={open ? `${listId}-${active}` : undefined}
            aria-description={
              tokens.length
                ? t("variables-in-field", {
                    names: tokens.map(({ name }) => spoken(name, variables, t)).join(", "),
                  })
                : undefined
            }
            {...props}
            className={cn(
              "h-full w-full min-w-0 bg-transparent",
              inputClassName,
              resting && "text-transparent",
            )}
            value={value}
            onChange={(e) => {
              onChange?.(e);
              setTyped(typedName(e.currentTarget));
              setActive(0);
            }}
            onKeyDown={keys}
            onFocus={(e) => {
              setFocused(true);
              onFocus?.(e);
            }}
            onBlur={(e) => {
              setFocused(false);
              setTyped(undefined);
              onBlur?.(e);
            }}
          />
          {resting && (
            <span
              aria-hidden="true"
              className={cn(
                "pointer-events-none absolute inset-0 flex items-center overflow-hidden whitespace-pre",
                inputClassName,
              )}
            >
              <Pills text={value} variables={variables} onPress={() => input.current?.focus()} />
            </span>
          )}
        </span>
      </Popover.Anchor>
      <Popover.Portal>
        <Popover.Content
          data-zone="ui"
          align="start"
          sideOffset={4}
          onOpenAutoFocus={(e) => e.preventDefault()}
          onCloseAutoFocus={(e) => e.preventDefault()}
          className={cn(MENU, "max-h-60 overflow-auto")}
        >
          <ul id={listId} role="listbox" aria-label={t("variables-suggestions")}>
            {matches.map((name, index) => (
              <Suggestion
                key={name}
                id={`${listId}-${index}`}
                name={name}
                selected={index === active}
                onPick={() => pick(name)}
              />
            ))}
          </ul>
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}

function Suggestion({
  id,
  name,
  selected,
  onPick,
}: {
  id: string;
  name: string;
  selected: boolean;
  onPick(): void;
}) {
  const row = useRef<HTMLLIElement>(null);
  useLayoutEffect(() => {
    if (selected) row.current?.scrollIntoView?.({ block: "nearest" });
  }, [selected]);
  return (
    <li
      ref={row}
      id={id}
      role="option"
      aria-selected={selected}
      className={cn(
        "flex h-row cursor-pointer items-center gap-2 rounded-sm px-2 hover:bg-bg-hover",
        selected && "bg-bg-hover",
      )}
      // Avant la perte du focus, qui fermerait la liste.
      onPointerDown={(e) => {
        e.preventDefault();
        onPick();
      }}
    >
      <Icon name="env.manage" className="text-fg-muted" />
      {name}
    </li>
  );
}

/** « baseUrl », ou « token (secrète) » : la couleur ne suffit pas. */
function spoken(name: string, { describe }: KnownVariables, t: (id: string) => string) {
  const { state } = describe(name);
  return state === "defined" ? name : `${name} (${t(`variables-state-${state}`)})`;
}

/** Texte dont chaque variable est une pastille. */
export function Pills({
  text,
  variables,
  readOnly,
  onPress,
}: {
  text: string;
  variables: KnownVariables;
  /** Texte à lire : les accolades restent pour la copie et les lecteurs d'écran. */
  readOnly?: boolean;
  /** Clic sur une pastille. */
  onPress?(): void;
}) {
  const tokens = tokensOf(text);
  return (
    <>
      {tokens.map(({ name, start }, index) => (
        <span key={index} className="contents">
          <span>{text.slice(tokens[index - 1]?.end ?? 0, start)}</span>
          <Pill name={name} variables={variables} readOnly={readOnly} onPress={onPress} />
        </span>
      ))}
      <span>{text.slice(tokens.at(-1)?.end ?? 0)}</span>
    </>
  );
}

function Pill({
  name,
  variables,
  readOnly,
  onPress,
}: {
  name: string;
  variables: KnownVariables;
  readOnly?: boolean;
  onPress?(): void;
}) {
  const { t } = useApp().i18n;
  const [open, setOpen] = useState(false);
  const timer = useRef<ReturnType<typeof setTimeout>>(undefined);
  const { state, text } = variables.describe(name);
  const edit = variables.edit(name);
  // Le pointeur doit pouvoir passer de la pastille à la bulle.
  const later = (next: boolean) => {
    clearTimeout(timer.current);
    timer.current = setTimeout(() => setOpen(next), next ? 250 : 200);
  };
  const pill = (
    <span
      data-state={state}
      className={cn("uf-pill pointer-events-auto", readOnly && "cursor-[inherit] align-middle")}
      onPointerEnter={() => later(true)}
      onPointerLeave={() => later(false)}
      onPointerDown={(e) => {
        clearTimeout(timer.current);
        setOpen(false);
        if (!onPress) return;
        e.preventDefault();
        onPress();
      }}
    >
      <Icon name={STATE_ICONS[state]} className="size-[0.95em]" />
      {readOnly ? (
        <span>
          <span className="text-[0px]">{"{{"}</span>
          {name}
          <span className="text-[0px]">{"}}"}</span>
        </span>
      ) : (
        name
      )}
    </span>
  );
  // Sans survol, rien de plus que la pastille : un tableau peut en avoir des centaines.
  if (!open || !text) return pill;
  return (
    <Popover.Root open onOpenChange={setOpen}>
      <Popover.Anchor asChild>{pill}</Popover.Anchor>
      <Popover.Portal>
        <Popover.Content
          data-zone="ui"
          align="start"
          sideOffset={4}
          onOpenAutoFocus={(e) => e.preventDefault()}
          onCloseAutoFocus={(e) => e.preventDefault()}
          onPointerEnter={() => clearTimeout(timer.current)}
          onPointerLeave={() => later(false)}
          // La pastille peut être dans un bouton : la bulle ne le presse pas.
          onClick={(e) => e.stopPropagation()}
          className="uf-var-tooltip z-50"
        >
          <p className="select-text">{text}</p>
          {edit && (
            <button
              type="button"
              className="cursor-pointer text-accent underline"
              onClick={() => {
                setOpen(false);
                edit();
              }}
            >
              {t(state === "undefined" ? "variables-create" : "variables-edit")}
            </button>
          )}
        </Popover.Content>
      </Popover.Portal>
    </Popover.Root>
  );
}
