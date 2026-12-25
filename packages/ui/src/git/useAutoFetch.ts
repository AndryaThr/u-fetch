import { useEffect } from "react";
import { useApp } from "../context";
import { useSignal } from "../reactive";

const EVERY = 5 * 60_000;

/** `git.autoFetch` : récupère les changements distants de la collection ouverte. */
export function useAutoFetch(collectionId: string | undefined) {
  const { settings, transport } = useApp();
  useSignal(settings.effective);
  const wanted = settings.get<boolean>("git.autoFetch") ?? false;
  useEffect(() => {
    if (!wanted || !collectionId) return;
    const fetch = async () => {
      // Une collection sans dépôt distant n'a rien à récupérer ; hors ligne, ce
      // travail de fond ne dérange personne et réessaie plus tard.
      const remotes = await transport.gitRemotes(collectionId);
      if (remotes.length > 0) await transport.gitFetch(collectionId, null, false);
    };
    const quiet = () => void fetch().catch(() => {});
    quiet();
    const timer = setInterval(quiet, EVERY);
    return () => clearInterval(timer);
  }, [wanted, collectionId, transport]);
}
