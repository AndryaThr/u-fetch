import { useState } from "react";
import type { CoreError } from "../bindings";

/** Action lancée par l'utilisateur : occupation et erreur du dernier essai. */
export function useTask() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<CoreError>();
  const run = async (action: () => Promise<unknown>) => {
    setBusy(true);
    setError(undefined);
    try {
      await action();
    } catch (reason) {
      setError(reason as CoreError);
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, setError, run };
}
