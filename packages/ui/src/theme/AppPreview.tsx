import { useEffect, useRef, type ReactNode } from "react";
import { useApp } from "../context";
import { Icon } from "../icons";
import { cn } from "../ui/cn";
import { Method } from "../ui/method";
import { applyScheme, cuesOf, type Scheme } from "./apply";

const REQUESTS = [
  ["GET", "/users"],
  ["POST", "/users"],
  ["PUT", "/users/42"],
  ["PATCH", "/users/42"],
  ["DELETE", "/users/42"],
] as const;

const Token = ({ name, children }: { name: string; children: ReactNode }) => (
  <span style={{ color: `var(--uf-syntax-${name})` }}>{children}</span>
);

/**
 * L'application en miniature (plan 78) : suit les réglages en cours (couleurs, style,
 * bordures, polices, densité), ou montre `scheme` sans l'appliquer à la fenêtre.
 */
export function AppPreview({ scheme, className }: { scheme?: Scheme; className?: string }) {
  const { t } = useApp().i18n;
  const root = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (root.current && scheme) applyScheme(root.current, scheme);
  }, [scheme]);
  const cues = scheme && cuesOf(scheme);
  return (
    <div
      ref={root}
      role="group"
      aria-label={t("theme-preview")}
      data-zone="ui"
      className={cn(
        "flex h-80 min-w-0 flex-col overflow-hidden rounded-md border border-input bg-bg-subtle text-fg",
        scheme && "uf-preview",
        className,
      )}
    >
      <div className="uf-frame flex min-h-0 flex-1 flex-col">
        <div className="uf-row flex min-h-0 flex-1">
          <div className="uf-zone flex w-2/5 max-w-56 flex-col border-r border-border bg-bg">
            <strong className="flex h-row items-center border-b border-border px-2">
              {t("theme-preview-collection")}
            </strong>
            {REQUESTS.map(([method, path], index) => (
              <span
                key={method}
                className={cn(
                  "flex h-row items-center gap-2 px-2",
                  index === 0 && "bg-bg-selected",
                  index === 1 && "bg-bg-hover",
                )}
              >
                <Method method={method} cues={cues} />
                <span className="truncate">{path}</span>
              </span>
            ))}
            <span className="truncate p-2 text-fg-muted">{t("theme-preview-muted")}</span>
          </div>
          <div className="uf-zone flex min-w-0 flex-1 flex-col border-border bg-bg">
            <div className="flex items-center gap-1.5 border-b border-border p-2">
              <span
                data-zone="editor"
                className="flex h-control min-w-0 flex-1 items-center truncate rounded-md border border-input bg-control px-2"
              >
                https://api.test/users
              </span>
              <span className="flex h-control shrink-0 items-center gap-1.5 rounded-md bg-accent px-2 text-accent-fg">
                <Icon name="action.send" />
                {t("request-send")}
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-x-3 px-2 py-1">
              {(["2xx", "3xx", "4xx", "5xx"] as const).map((bucket, index) => (
                <strong
                  key={bucket}
                  style={{ color: `var(--uf-color-status-${bucket})` }}
                  className="whitespace-nowrap"
                >
                  {cues?.shapes[`status.${bucket}`] && (
                    <span aria-hidden>{`${cues.shapes[`status.${bucket}`]} `}</span>
                  )}
                  {[200, 304, 404, 500][index]}
                </strong>
              ))}
            </div>
            <pre data-zone="output" className="min-h-0 flex-1 overflow-hidden px-2">
              {"{\n  "}
              <Token name="property">{'"id"'}</Token>: <Token name="number">42</Token>
              {",\n  "}
              <Token name="property">{'"name"'}</Token>: <Token name="string">{'"Ada"'}</Token>
              {",\n  "}
              <Token name="property">{'"admin"'}</Token>: <Token name="keyword">{"true"}</Token>{" "}
              <Token name="comment">{"// fi => !="}</Token>
              {"\n}"}
            </pre>
          </div>
        </div>
        <div
          data-zone="console"
          className="uf-zone shrink-0 truncate border-t border-border bg-bg px-2 py-1 text-fg-muted"
        >
          GET https://api.test/users <span className="text-success">200</span> 38 ms
        </div>
      </div>
    </div>
  );
}
