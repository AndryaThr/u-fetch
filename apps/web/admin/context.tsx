import type { I18n, Language } from "@u-fetch/ui/i18n";
import { createContext, useCallback, useContext, useEffect, useEffectEvent, useState } from "react";
import { ApiError, type Api } from "./api";

export interface AdminServices {
  api: Api;
  i18n: I18n;
  language: Language;
  /** Paramètres de l'adresse : l'écran, ses filtres, sa période. */
  query: URLSearchParams;
  /** Change l'adresse ; une valeur vide retire le paramètre. */
  go(change: Record<string, string>, options?: { fresh?: boolean; replace?: boolean }): void;
}

export const AdminContext = createContext<AdminServices | undefined>(undefined);

export function useAdmin(): AdminServices {
  const services = useContext(AdminContext);
  if (!services) throw new Error("useAdmin() hors de <AdminContext.Provider>");
  return services;
}

/** Texte d'un refus du serveur. */
export function useErrorText() {
  const { t } = useAdmin().i18n;
  return (error: ApiError) => {
    const known = `admin-error-${error.code}`;
    const text = t(known, { minutes: Math.ceil(error.wait / 60), seconds: error.wait });
    return text === known ? t("admin-error-other", { code: error.code }) : text;
  };
}

/** Données du serveur, relues quand `key` change ou par `reload`. */
export function useData<T>(key: string, read: () => Promise<T>) {
  const [state, setState] = useState<{ data?: T; error?: ApiError }>({});
  const [turn, setTurn] = useState(0);
  const latest = useEffectEvent(read);
  useEffect(() => {
    let current = true;
    latest().then(
      (data) => current && setState({ data }),
      (error: unknown) => current && setState((old) => ({ ...old, error: error as ApiError })),
    );
    return () => {
      current = false;
    };
  }, [key, turn]);
  const reload = useCallback(() => setTurn((count) => count + 1), []);
  return { data: state.data, error: state.error, reload };
}

/** Action en cours et son refus. */
export function useAction() {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<ApiError>();
  const run = async (action: () => Promise<unknown>): Promise<boolean> => {
    setBusy(true);
    setError(undefined);
    try {
      await action();
      return true;
    } catch (reason) {
      setError(reason instanceof ApiError ? reason : new ApiError("offline"));
      return false;
    } finally {
      setBusy(false);
    }
  };
  return { busy, error, run };
}

const DAY = 86_400;
export const today = () => Math.floor(Date.now() / 1000 / DAY);
/** `2026-12-26` ↔ jours depuis 1970, en UTC comme le serveur. */
export const dayOf = (text: string) => Math.floor(Date.parse(text) / 1000 / DAY);
export const dateOf = (day: number) => new Date(day * DAY * 1000).toISOString().slice(0, 10);

export function useFormats() {
  const { language } = useAdmin();
  const number = new Intl.NumberFormat(language);
  const time = new Intl.DateTimeFormat(language, { dateStyle: "medium", timeStyle: "short" });
  const day = new Intl.DateTimeFormat(language, { dateStyle: "medium", timeZone: "UTC" });
  return {
    number: (value: number) => number.format(value),
    /** Secondes, à l'heure de cet ordinateur. */
    time: (seconds: number) => time.format(seconds * 1000),
    day: (value: number) => day.format(value * DAY * 1000),
  };
}
