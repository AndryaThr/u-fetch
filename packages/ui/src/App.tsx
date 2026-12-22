import { useEffect } from "react";
import type { Transport } from "./transport";

/**
 * Racine de l'interface.
 *
 * Étape 1 du plan 77 (socle React) : la coque, les services partagés et les
 * écrans sont remontés aux étapes 4 et 5. Seul le signal de démarrage
 * (`ui_ready`, mesure `startup/ui_ready` du plan 05) est déjà branché, pour que
 * le banc et le test de lancement de `cargo xtask package` restent valables.
 */
export function App({ transport }: { transport: Transport }) {
  useEffect(() => {
    const frame = requestAnimationFrame(() => void transport.uiReady());
    return () => cancelAnimationFrame(frame);
  }, [transport]);

  return <div className="uf-root" />;
}
