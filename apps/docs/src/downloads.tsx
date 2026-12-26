import { Icon } from "@u-fetch/ui/icons";
import { ButtonLink } from "./layout";
import { REPOSITORY, TEXT, type Lang } from "./text";

/** Fichier publié ; son adresse est `/downloads/<version>/<name>`. */
export interface Package {
  name: string;
  system: "windows" | "linux";
  kind: keyof (typeof TEXT)["en"]["downloads"]["kinds"];
  size: number;
  sha256: string;
}
export interface Release {
  version: string;
  channel: "stable" | "nightly";
  /** AAAA-MM-JJ. */
  date: string;
  files: Package[];
}

const SYSTEMS = ["windows", "linux"] as const;

function size(lang: Lang, bytes: number) {
  return new Intl.NumberFormat(lang, {
    style: "unit",
    unit: "megabyte",
    maximumFractionDigits: 1,
  }).format(bytes / 1e6);
}

function Files({ lang, release }: { lang: Lang; release: Release }) {
  const text = TEXT[lang].downloads;
  return (
    <div className="grid gap-6 lg:grid-cols-2" data-systems>
      {SYSTEMS.map((system) => {
        const files = release.files.filter((file) => file.system === system);
        if (files.length === 0) return null;
        return (
          <section
            key={system}
            data-system={system}
            aria-label={text.systems[system]}
            className="rounded-lg border border-border bg-bg p-6"
          >
            <h3 className="flex items-baseline gap-3 text-[1.3rem] font-semibold">
              {text.systems[system]}
              <span data-yours hidden className="text-[0.9rem] font-medium text-accent">
                {text.forYou}
              </span>
            </h3>
            <ul className="mt-4 divide-y divide-border">
              {files.map((file, i) => (
                <li key={file.name} className="flex flex-col gap-2 py-4">
                  <div className="flex flex-wrap items-center justify-between gap-3">
                    <span>
                      <span className="block font-medium">{text.kinds[file.kind]}</span>
                      <span className="text-fg-muted">{size(lang, file.size)}</span>
                    </span>
                    <ButtonLink
                      url={`/downloads/${release.version}/${file.name}`}
                      primary={i === 0}
                      icon="action.export"
                    >
                      {TEXT[lang].home.download}
                      <span className="sr-only"> {file.name}</span>
                    </ButtonLink>
                  </div>
                  <p className="text-[0.85rem] text-fg-muted">
                    {text.checksum}{" "}
                    <code className="font-editor break-all select-all">{file.sha256}</code>
                  </p>
                </li>
              ))}
            </ul>
          </section>
        );
      })}
    </div>
  );
}

export function Downloads({ lang, releases }: { lang: Lang; releases: Release[] }) {
  const text = TEXT[lang].downloads;
  const date = (value: string) =>
    new Intl.DateTimeFormat(lang, { dateStyle: "long", timeZone: "UTC" }).format(new Date(value));
  const stable = releases.filter((release) => release.channel === "stable");
  const nightly = releases.find((release) => release.channel === "nightly");
  const [latest, ...older] = stable;
  const heading = (release: Release) => (
    <>
      {text.version} {release.version}{" "}
      <time dateTime={release.date} className="text-[1rem] font-normal text-fg-muted">
        {date(release.date)}
      </time>
    </>
  );
  return (
    <main id="content" className="mx-auto max-w-[1100px] px-4 py-14 sm:px-6">
      <h1 className="text-[clamp(1.9rem,1.4rem+1.6vw,2.6rem)] leading-tight font-semibold tracking-tight">
        {text.title}
      </h1>
      <p className="mt-3 text-[1.1rem] text-fg-muted">{text.lead}</p>
      {latest ? (
        <>
          <h2 className="mt-10 mb-4 text-[1.4rem] font-semibold">{heading(latest)}</h2>
          <Files lang={lang} release={latest} />
        </>
      ) : (
        <section className="mt-10 rounded-lg border border-border bg-bg-subtle p-6 sm:p-8">
          <h2 className="text-[1.4rem] font-semibold">{text.none}</h2>
          <p className="mt-2 max-w-[62ch] leading-relaxed text-fg-muted">{text.noneText}</p>
          <div className="mt-5 flex flex-wrap gap-3">
            <ButtonLink url="/app/" primary icon="action.external">
              {TEXT[lang].site.app}
            </ButtonLink>
            <ButtonLink url={`${REPOSITORY}/blob/main/CONTRIBUTING.md`} icon="action.code">
              {text.build}
            </ButtonLink>
          </div>
        </section>
      )}
      {nightly && (
        <details className="mt-10">
          <summary className="cursor-pointer rounded-sm font-semibold">
            {text.nightly} ({nightly.version}, {date(nightly.date)})
          </summary>
          <div className="mt-4">
            <Files lang={lang} release={nightly} />
          </div>
        </details>
      )}
      {latest && (
        <section className="mt-14">
          <h2 className="text-[1.4rem] font-semibold">{text.verify}</h2>
          <p className="mt-2 text-fg-muted">{text.verifyText}</p>
          <div className="mt-4 grid gap-4 lg:grid-cols-2">
            {(
              [
                ["windows", "Windows (PowerShell)", "Get-FileHash .\\"],
                ["linux", "Linux", "sha256sum "],
              ] as const
            ).map(([system, title, command]) => {
              const file = latest.files.find((one) => one.system === system);
              return (
                file && (
                  <figure key={system} className="code">
                    <figcaption>{title}</figcaption>
                    <pre tabIndex={0}>
                      <code>{command + file.name}</code>
                    </pre>
                  </figure>
                )
              );
            })}
          </div>
        </section>
      )}
      {older.length > 0 && (
        <section className="mt-14">
          <h2 className="text-[1.4rem] font-semibold">{text.older}</h2>
          <div className="mt-4 divide-y divide-border border-y border-border">
            {older.map((release) => (
              <details key={release.version} className="group">
                <summary className="flex cursor-pointer list-none items-center gap-3 rounded-sm py-4 font-semibold [&::-webkit-details-marker]:hidden">
                  <Icon name="tree.expand" className="text-fg-muted group-open:rotate-90" />
                  <span>{heading(release)}</span>
                </summary>
                <div className="pb-6">
                  <Files lang={lang} release={release} />
                </div>
              </details>
            ))}
          </div>
        </section>
      )}
    </main>
  );
}
