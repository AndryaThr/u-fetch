import { useState } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { CodeEditor } from "../request/CodeEditor";
import { Button } from "../ui/button";
import { Input, Select } from "../ui/field";

const PHASES = ["onOpen", "onMessage", "onClose"] as const;
type ScriptsValue = Record<string, unknown>;

/** Scripts d'une session : ouverture, message, fermeture, et par nom d'événement. */
export function RealtimeScripts({
  scripts = {},
  named,
  onChange,
}: {
  scripts?: ScriptsValue;
  /** Le protocole nomme ses événements. */
  named: boolean;
  onChange(scripts: ScriptsValue | undefined): void;
}) {
  const { t } = useApp().i18n;
  const events = (scripts.onEvent ?? {}) as Record<string, string>;
  const [phase, setPhase] = useState<string>("onMessage");
  const [name, setName] = useState("");
  const event = phase.startsWith("event:") ? phase.slice(6) : undefined;
  const value = event === undefined ? scripts[phase] : events[event];
  const set = (code: string) => {
    const next = { ...scripts };
    if (event === undefined) {
      if (code) next[phase] = code;
      else delete next[phase];
    } else next.onEvent = { ...events, [event]: code };
    onChange(Object.keys(next).length ? next : undefined);
  };
  const removeEvent = () => {
    const { [event!]: _, ...rest } = events;
    const next: ScriptsValue = { ...scripts, onEvent: rest };
    if (Object.keys(rest).length === 0) delete next.onEvent;
    setPhase("onMessage");
    onChange(Object.keys(next).length ? next : undefined);
  };
  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex flex-wrap items-center gap-2 border-b border-border p-2">
        <Select
          aria-label={t("realtime-script-phase")}
          value={phase}
          onChange={(e) => setPhase(e.target.value)}
        >
          {PHASES.map((key) => (
            <option key={key} value={key}>
              {t(`realtime-script-${key}`)}
            </option>
          ))}
          {Object.keys(events).map((key) => (
            <option key={key} value={`event:${key}`}>
              {t("realtime-script-event", { name: key })}
            </option>
          ))}
        </Select>
        {event !== undefined && (
          <Button
            variant="ghost"
            size="icon"
            aria-label={t("realtime-script-event-remove")}
            title={t("realtime-script-event-remove")}
            onClick={removeEvent}
          >
            <Icon name="action.delete" />
          </Button>
        )}
        {named && (
          <>
            <Input
              aria-label={t("realtime-script-event-name")}
              placeholder={t("realtime-script-event-name")}
              value={name}
              onChange={(e) => setName(e.target.value)}
            />
            <Button
              disabled={!name.trim() || name.trim() in events}
              onClick={() => {
                onChange({ ...scripts, onEvent: { ...events, [name.trim()]: "" } });
                setPhase(`event:${name.trim()}`);
                setName("");
              }}
            >
              {t("realtime-script-event-add")}
            </Button>
          </>
        )}
        <span className="text-fg-muted">{t("realtime-script-hint")}</span>
      </div>
      <div className="min-h-0 flex-1">
        <CodeEditor
          key={phase}
          label={t("realtime-script-code")}
          language="javascript"
          value={typeof value === "string" ? value : ""}
          onChange={set}
        />
      </div>
    </div>
  );
}
