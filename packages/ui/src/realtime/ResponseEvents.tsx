import { useState } from "react";
import type { Event as RealtimeEvent } from "../bindings";
import { Journal } from "./Journal";

/** Réponse d'une requête ordinaire qui s'est révélée être un flux d'événements (plan 43). */
export default function ResponseEvents({ events }: { events: readonly RealtimeEvent[] }) {
  // Effacer n'agit que sur l'affichage : le body reçu reste entier.
  const [cleared, setCleared] = useState(0);
  const shown = cleared ? events.filter((event) => event.seq > cleared) : events;
  const totals = {
    sent: 0,
    received: shown.length,
    bytes: shown.reduce((sum, event) => sum + event.size, 0),
  };
  return (
    <Journal
      state={{ phase: "closed", attempt: 0, events: shown, totals, reports: [] }}
      onClear={() => setCleared(events.at(-1)?.seq ?? 0)}
    />
  );
}
