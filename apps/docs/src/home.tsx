import { Icon, type IconName } from "@u-fetch/ui/icons";
import { BrowserLimit, LocalData, RoundTrips } from "./art";
import { ButtonLink, LINK, Shot } from "./layout";
import { href } from "./pages";
import { REPOSITORY, SHOTS, TEXT, type Lang } from "./text";

const PROTOCOLS: [IconName, string][] = [
  ["protocol.http", "HTTP"],
  ["protocol.graphql", "GraphQL"],
  ["protocol.grpc", "gRPC"],
  ["protocol.soap", "SOAP"],
  ["protocol.ws", "WebSocket"],
  ["protocol.sse", "Server-sent events"],
  ["protocol.sio", "Socket.IO"],
  ["protocol.mqtt", "MQTT"],
  ["protocol.mcp", "MCP"],
  ["protocol.llm", "LLM"],
];

const H2 = "text-[clamp(1.6rem,1.1rem+1.8vw,2.4rem)] leading-tight font-semibold tracking-tight";
const WRAP = "mx-auto max-w-[1280px] px-4 sm:px-6";

export function Home({ lang, size }: { lang: Lang; size: { width: number; height: number } }) {
  const text = TEXT[lang].home;
  const { site } = TEXT[lang];
  const cell = (value: string) =>
    value === "yes" || value === "no" ? (
      <span className={value === "yes" ? "text-success" : "text-fg-muted"}>
        <Icon
          name={value === "yes" ? "status.done" : "action.close"}
          label={value === "yes" ? text.yes : text.no}
        />
      </span>
    ) : (
      value
    );
  return (
    <main id="content">
      <section className="relative overflow-clip border-b border-border">
        <RoundTrips side="top" className="absolute inset-x-0 top-3 h-10 w-full lg:top-5 lg:h-16" />
        <RoundTrips
          side="bottom"
          className="absolute inset-x-0 bottom-3 h-10 w-full lg:bottom-5 lg:h-16"
        />
        <div className="relative mx-auto grid max-w-[1440px] items-center gap-12 px-4 py-16 sm:px-6 lg:grid-cols-[minmax(0,5fr)_minmax(0,7fr)] lg:py-24">
          <div className="flex flex-col items-start gap-6">
            <h1 className="text-[clamp(2.3rem,1.4rem+3.2vw,4rem)] leading-[1.05] font-semibold tracking-[-0.03em] text-balance">
              {text.title}
            </h1>
            <p className="max-w-[34rem] text-[1.15rem] leading-relaxed text-fg-muted">
              {text.lead}
            </p>
            <div className="flex flex-wrap gap-3">
              <ButtonLink url={href(lang, "downloads.md")} primary large icon="action.export">
                {text.download}
              </ButtonLink>
              <ButtonLink url="/app/" large icon="action.external">
                {site.app}
              </ButtonLink>
              <ButtonLink url={REPOSITORY} large icon="action.code">
                {site.source}
              </ButtonLink>
            </div>
            <p className="bg-bg text-fg-muted">{text.note}</p>
          </div>
          <Shot lang={lang} name="request" size={size} first className="lg:-mr-[14vw]" />
        </div>
      </section>

      <section className={`${WRAP} py-20 lg:py-28`}>
        <h2 className={H2}>{text.tour}</h2>
        <div className="mt-14 flex flex-col gap-20 lg:gap-28">
          {SHOTS.map((name, i) => (
            <article
              key={name}
              className={`grid items-center gap-8 lg:gap-14 ${i % 2 ? "lg:grid-cols-[minmax(0,7fr)_minmax(0,4fr)]" : "lg:grid-cols-[minmax(0,4fr)_minmax(0,7fr)]"}`}
            >
              <div className={i % 2 ? "lg:order-last" : ""}>
                <h3 className="text-[1.45rem] leading-snug font-semibold tracking-tight">
                  {text.shots[name].title}
                </h3>
                <p className="mt-3 max-w-[60ch] leading-relaxed text-fg-muted">
                  {text.shots[name].text}
                </p>
              </div>
              <Shot lang={lang} name={name} size={size} />
            </article>
          ))}
        </div>
      </section>

      <section className="border-y border-border bg-bg-subtle">
        <div className={`${WRAP} grid gap-10 py-16 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]`}>
          <div>
            <h2 className={H2}>{text.protocols}</h2>
            <p className="mt-3 text-fg-muted">{text.protocolsText}</p>
          </div>
          <ul className="grid grid-cols-2 content-center gap-x-6 gap-y-5 sm:grid-cols-3 lg:grid-cols-4">
            {PROTOCOLS.map(([icon, name]) => (
              <li key={name} className="flex items-center gap-3 font-medium">
                <Icon name={icon} className="size-6 text-accent" />
                {name}
              </li>
            ))}
          </ul>
        </div>
      </section>

      <section
        className={`${WRAP} grid items-center gap-12 py-20 lg:grid-cols-[minmax(0,5fr)_minmax(0,6fr)] lg:py-28`}
      >
        <LocalData className="w-full max-w-[520px] max-lg:mx-auto" />
        <div>
          <h2 className={H2}>{text.data}</h2>
          <p className="mt-3 text-[1.1rem] text-fg-muted">{text.dataText}</p>
          <dl className="mt-8 divide-y divide-border border-y border-border">
            {text.dataPoints.map(([title, detail]) => (
              <div key={title} className="py-5">
                <dt className="font-semibold">{title}</dt>
                <dd className="mt-1 leading-relaxed text-fg-muted">{detail}</dd>
              </div>
            ))}
          </dl>
        </div>
      </section>

      <section className="border-y border-border bg-bg-subtle">
        <div className={`${WRAP} py-20 lg:py-28`}>
          <h2 className={H2}>{text.compare}</h2>
          <p className="mt-3 max-w-[62ch] text-[1.1rem] text-fg-muted">{text.compareText}</p>
          <div className="scroll mt-10" tabIndex={0} role="region" aria-label={text.compare}>
            <table>
              <thead>
                <tr>
                  <td />
                  <th scope="col">{text.desktop}</th>
                  <th scope="col">{text.web}</th>
                </tr>
              </thead>
              <tbody>
                {text.rows.map(([name, desktop, web]) => (
                  <tr key={name}>
                    <th scope="row">{name}</th>
                    <td>{cell(desktop!)}</td>
                    <td>{cell(web!)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
          <div className="mt-8 grid items-center gap-8 rounded-lg border border-border bg-bg p-6 md:grid-cols-[1fr_2fr] lg:p-8">
            <BrowserLimit className="w-full max-w-[380px] max-md:mx-auto" />
            <div>
              <h3 className="text-[1.25rem] font-semibold">{text.cors}</h3>
              <p className="mt-2 leading-relaxed text-fg-muted">{text.corsText}</p>
              <p className="mt-3">
                <a href={href(lang, "docs/browser-limits.md")} className={LINK}>
                  {text.corsLink}
                </a>
              </p>
            </div>
          </div>

          <h2 className={`${H2} mt-20`}>{text.choose}</h2>
          <div className="scroll mt-8" tabIndex={0} role="region" aria-label={text.choose}>
            <table>
              <thead>
                <tr>
                  <th scope="col">{text.need}</th>
                  <th scope="col" colSpan={2}>
                    {text.take}
                  </th>
                </tr>
              </thead>
              <tbody>
                {text.needs.map(([need, choice, why]) => (
                  <tr key={need}>
                    <th scope="row">{need}</th>
                    <td className="font-semibold whitespace-nowrap max-md:whitespace-normal">
                      {choice}
                    </td>
                    <td className="text-fg-muted">{why}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </div>
      </section>

      <section
        className={`${WRAP} grid gap-10 py-20 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)] lg:py-28`}
      >
        <div>
          <h2 className={H2}>{text.questions}</h2>
          <p className="mt-4">
            <a href={href(lang, "docs/faq.md")} className={LINK}>
              {text.allQuestions}
            </a>
          </p>
        </div>
        <div className="divide-y divide-border border-y border-border">
          {text.faq.map(([question, answer]) => (
            <details key={question} className="group">
              <summary className="flex cursor-pointer list-none items-center gap-3 rounded-sm py-4 font-semibold [&::-webkit-details-marker]:hidden">
                <Icon
                  name="tree.expand"
                  className="text-fg-muted transition-transform group-open:rotate-90"
                />
                {question}
              </summary>
              <p className="max-w-[68ch] pb-5 pl-7 leading-relaxed text-fg-muted">{answer}</p>
            </details>
          ))}
        </div>
      </section>

      <section className="border-t border-border">
        <div className={`${WRAP} flex flex-wrap items-center justify-between gap-6 py-16`}>
          <h2 className={H2}>{text.ready}</h2>
          <div className="flex flex-wrap gap-3">
            <ButtonLink url={href(lang, "downloads.md")} primary large icon="action.export">
              {text.download}
            </ButtonLink>
            <ButtonLink url={href(lang, "docs/getting-started.md")} large>
              {text.guide}
            </ButtonLink>
            <ButtonLink url={REPOSITORY} large icon="action.code">
              {site.source}
            </ButtonLink>
          </div>
        </div>
      </section>
    </main>
  );
}
