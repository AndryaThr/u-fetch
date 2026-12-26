import type { FeedbackDraft, FeedbackTechnical } from "../bindings";
import type { Language } from "../i18n";
import { createSignal, type Accessor } from "../reactive";
import type { Transport } from "../transport";

/** Ouverture du formulaire de feedback depuis n'importe quel écran (plan 80). */
export interface Feedback {
  /** Faux si cette installation cache le feedback, ou tant que le cœur n'a pas répondu. */
  available: Accessor<boolean>;
  /** Champs déjà remplis du formulaire ouvert. */
  opened: Accessor<Partial<FeedbackDraft> | undefined>;
  open(filled?: Partial<FeedbackDraft>): void;
  close(): void;
  /** Ce que la case « informations techniques » joindrait. */
  technical(language: Language): Promise<FeedbackTechnical | null>;
}

export function createFeedback(transport: Transport): Feedback {
  const [available, setAvailable] = createSignal(false);
  const [opened, setOpened] = createSignal<Partial<FeedbackDraft>>();
  const technical = (language: Language) => transport.feedbackInfo(language);
  void technical("en").then(
    (info) => setAvailable(info !== null),
    () => {},
  );
  return {
    available,
    opened,
    open: (filled = {}) => setOpened(filled),
    close: () => setOpened(undefined),
    technical,
  };
}
