import { useEffect, useState } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { useSignal } from "../reactive";
import { AppPreview } from "../theme/AppPreview";
import { ThemeEditor } from "../theme/ThemeEditor";
import { cn } from "../ui/cn";
import { Input } from "../ui/field";
import { ErrorText } from "../ui/notice";
import { Pane } from "../ui/pane";
import { Split } from "../ui/split";
import { AgentServer } from "./AgentServer";
import { PAGES, pageOf, type PageId } from "./pages";
import { SettingRow } from "./SettingRow";
import { fields, labelId, type Field } from "./settings";

/**
 * Paramètres, générés depuis le JSON Schema : une page par usage, un widget par
 * type, provenance de chaque valeur et retour à la valeur héritée. La recherche
 * porte sur toutes les pages. Les modifications vont dans la couche utilisateur.
 */
export function SettingsView({ collectionId }: { collectionId?: string }) {
  const { i18n, transport, settings } = useApp();
  const { t } = i18n;
  const effective = useSignal(settings.effective);
  const error = useSignal(settings.error);
  const [all, setAll] = useState<Field[]>();
  const [query, setQuery] = useState("");
  const [page, setPage] = useState<PageId>("appearance");
  const [editing, setEditing] = useState(false);

  useEffect(() => {
    void transport.settingsSchema().then((schema) => setAll(fields(schema)));
  }, [transport]);

  const wanted = query.trim().toLowerCase();
  const visible = (all ?? []).filter((field) => {
    if (!wanted) return pageOf(field.path) === page;
    const id = labelId(field.path);
    return [field.path, t(id), t(`${id}-help`)].some((s) => s.toLowerCase().includes(wanted));
  });
  const shown = PAGES.filter((item) =>
    wanted ? visible.some((field) => pageOf(field.path) === item.id) : item.id === page,
  );
  const preview = !wanted && (page === "appearance" || page === "fonts");

  const section = (id: PageId, category: string, title: boolean) => {
    const rows = visible.filter(
      (field) => pageOf(field.path) === id && field.category === category,
    );
    return (
      <section key={category} aria-labelledby={title ? `uf-settings-${category}` : undefined}>
        {title && (
          <h3 id={`uf-settings-${category}`} className="pt-4 pb-1 font-semibold text-fg-muted">
            {t(`settings-category-${category}`)}
          </h3>
        )}
        <div className="divide-y divide-border">
          {rows.map((field) => (
            <SettingRow key={field.path} field={field} onEditSchemes={() => setEditing(true)} />
          ))}
        </div>
      </section>
    );
  };

  return (
    <Split id="settings" size={230}>
      <Pane className="flex-1 gap-3 border-r border-border p-3">
        <h1 className="px-2 pt-1 text-[1.4em] font-semibold">{t("settings-title")}</h1>
        <Input
          type="search"
          aria-label={t("settings-search")}
          placeholder={t("settings-search")}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
        />
        <nav
          aria-label={t("settings-title")}
          className="flex min-h-0 flex-col gap-0.5 overflow-auto"
        >
          {PAGES.map((item) => {
            const current = shown.includes(item);
            return (
              <button
                key={item.id}
                type="button"
                aria-current={current && !wanted ? "page" : undefined}
                className={cn(
                  "flex h-control shrink-0 cursor-pointer items-center gap-2.5 rounded-md px-2 text-left hover:bg-bg-hover",
                  current && "bg-bg-selected",
                  wanted && !current && "text-fg-muted",
                )}
                onClick={() => {
                  setQuery("");
                  setPage(item.id);
                }}
              >
                <Icon name={item.icon} className="text-fg-muted" />
                <span className="truncate">{t(`settings-page-${item.id}`)}</span>
              </button>
            );
          })}
        </nav>
      </Pane>
      <Pane className="flex-1">
        {(error || (effective?.warnings.length ?? 0) > 0) && (
          <div className="flex shrink-0 flex-col gap-1 border-b border-border px-5 py-3">
            <ErrorText error={error} />
            {effective?.warnings.map((warning, index) => (
              <p key={index} className="text-warning">
                {i18n.error(warning)}
              </p>
            ))}
          </div>
        )}
        <div className="@container flex min-h-0 flex-1 flex-col">
          <div
            key={wanted ? "search" : page}
            className={cn(
              "flex min-h-0 flex-1",
              preview ? "flex-col-reverse @4xl:flex-row" : "flex-col",
            )}
          >
            <div
              tabIndex={0}
              role="region"
              aria-label={wanted ? t("settings-search") : t(`settings-page-${page}`)}
              className="min-h-0 min-w-0 flex-1 overflow-auto px-5 pb-6"
            >
              {all && visible.length === 0 && (
                <p className="py-5 text-fg-muted">{t("settings-empty")}</p>
              )}
              {shown.map((item) => {
                const categories = [
                  ...new Set(
                    visible.filter((f) => pageOf(f.path) === item.id).map((f) => f.category),
                  ),
                ];
                return (
                  <div key={item.id}>
                    <h2 id={`uf-page-${item.id}`} className="pt-5 text-[1.2em] font-semibold">
                      {t(`settings-page-${item.id}`)}
                    </h2>
                    {categories.map((category) =>
                      section(item.id, category, categories.length > 1),
                    )}
                    {item.id === "agents" && !wanted && <AgentServer collectionId={collectionId} />}
                  </div>
                );
              })}
            </div>
            {preview && (
              <div className="shrink-0 border-b border-border p-4 @4xl:w-2/5 @4xl:max-w-xl @4xl:border-b-0 @4xl:border-l">
                <h2 className="pb-2 font-semibold">{t("theme-preview")}</h2>
                <AppPreview className="h-56 @4xl:h-96" />
              </div>
            )}
          </div>
        </div>
        {editing && <ThemeEditor onClose={() => setEditing(false)} />}
      </Pane>
    </Split>
  );
}
