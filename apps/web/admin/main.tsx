import { AppContext, type AppServices } from "@u-fetch/ui/context";
import { createI18n, negotiate } from "@u-fetch/ui/i18n";
import { Icon } from "@u-fetch/ui/icons";
import { applyScheme, resolveScheme } from "@u-fetch/ui/theme/apply";
import { Button } from "@u-fetch/ui/ui/button";
import { useCallback, useEffect, useMemo, useState } from "react";
import { createRoot } from "react-dom/client";
import { createApi } from "./api";
import { Audit } from "./Audit";
import { AdminContext, type AdminServices } from "./context";
import { Dashboard } from "./Dashboard";
import { FeedbackDetail } from "./FeedbackDetail";
import { FeedbackList } from "./FeedbackList";
import { Login } from "./Login";
import "./style.css";

const texts = import.meta.glob<string>("../../../locales/*/admin.ftl", {
  query: "?raw",
  import: "default",
  eager: true,
});
const language = negotiate(navigator.languages);
const i18n = createI18n(language, texts);
const { t } = i18n;
const VIEWS = { dashboard: "app.load", feedback: "app.feedback", audit: "app.history" } as const;
type View = keyof typeof VIEWS;

function Admin() {
  const [open, setOpen] = useState<boolean>();
  const [query, setQuery] = useState(() => new URLSearchParams(location.search));
  const [api] = useState(() => createApi(() => setOpen(false)));

  useEffect(() => {
    void api.resume().then(setOpen);
    const back = () => setQuery(new URLSearchParams(location.search));
    addEventListener("popstate", back);
    return () => removeEventListener("popstate", back);
  }, [api]);

  const go = useCallback<AdminServices["go"]>((change, { fresh, replace } = {}) => {
    const next = new URLSearchParams(fresh ? "" : location.search);
    for (const [name, value] of Object.entries(change))
      if (value) next.set(name, value);
      else next.delete(name);
    history[replace ? "replaceState" : "pushState"](null, "", next.size ? `?${next}` : ".");
    setQuery(next);
  }, []);
  const services = useMemo(() => ({ api, i18n, language, query, go }), [api, query, go]);

  if (open === undefined) return null;
  const asked = query.get("view") as View;
  const view = Object.hasOwn(VIEWS, asked ?? "") ? asked : "dashboard";
  const ticket = view === "feedback" ? query.get("ticket") : null;
  return (
    <AdminContext.Provider value={services}>
      {open ? (
        <div className="flex h-full flex-col">
          <header className="flex flex-wrap items-center gap-x-6 gap-y-2 border-b border-border bg-bg px-4 py-2">
            <h1 className="font-semibold">{t("admin-title")}</h1>
            <nav aria-label={t("admin-title")} className="flex flex-wrap gap-1">
              {(Object.keys(VIEWS) as View[]).map((name) => (
                <Button
                  key={name}
                  variant="ghost"
                  aria-current={name === view ? "page" : undefined}
                  className="aria-[current]:bg-bg-selected aria-[current]:text-fg"
                  onClick={() => go({ view: name }, { fresh: true })}
                >
                  <Icon name={VIEWS[name]} />
                  {t(`admin-${name}`)}
                </Button>
              ))}
            </nav>
            <div className="ml-auto flex flex-wrap gap-2">
              <Button onClick={() => void api.logout(false).catch(() => setOpen(false))}>
                {t("admin-logout")}
              </Button>
              <Button onClick={() => void api.logout(true).catch(() => setOpen(false))}>
                {t("admin-logout-all")}
              </Button>
            </div>
          </header>
          <main tabIndex={-1} className="min-h-0 flex-1 overflow-auto">
            <div className="mx-auto max-w-[1300px] p-4">
              {view === "dashboard" && <Dashboard />}
              {view === "audit" && <Audit />}
              {view === "feedback" && !ticket && <FeedbackList />}
              {ticket && <FeedbackDetail key={ticket} ticket={ticket} />}
            </div>
          </main>
        </div>
      ) : (
        <Login onOpen={() => setOpen(true)} />
      )}
    </AdminContext.Provider>
  );
}

const root = document.documentElement;
root.lang = language;
document.title = `${t("admin-title")} · u-fetch`;
const dark = matchMedia("(prefers-color-scheme: dark)");
const paint = () =>
  applyScheme(root, resolveScheme(dark.matches ? "u-fetch-dark" : "u-fetch-light"));
dark.addEventListener("change", paint);
paint();
createRoot(document.getElementById("root")!).render(
  // Les composants partagés ne lisent ici que les textes.
  <AppContext.Provider value={{ i18n, language } as unknown as AppServices}>
    <div className="uf-root" data-zone="ui">
      <Admin />
    </div>
  </AppContext.Provider>,
);
