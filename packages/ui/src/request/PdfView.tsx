import { useEffect, useRef, useState } from "react";
import {
  getDocument,
  GlobalWorkerOptions,
  type PDFDocumentProxy,
} from "pdfjs-dist/legacy/build/pdf.mjs";
import worker from "pdfjs-dist/legacy/build/pdf.worker.min.mjs?worker&url";
import { useApp } from "../context";
import { bodyPath } from "./response";

GlobalWorkerOptions.workerSrc = worker;

/**
 * Pages d'un PDF, dessinées ici : le même rendu partout, sans les scripts du document
 * ni accès au réseau. Une page ne se dessine qu'à l'approche de l'écran.
 */
export default function PdfView({ execId }: { execId: number }) {
  const { i18n, transport } = useApp();
  const { t } = i18n;
  const [document, setDocument] = useState<PDFDocumentProxy>();
  const [failed, setFailed] = useState<"password" | "invalid">();
  useEffect(() => {
    const controller = new AbortController();
    const { signal } = controller;
    let close = () => {};
    transport
      .readBody(bodyPath(execId), signal)
      .then((response) => response.arrayBuffer())
      .then((data) => {
        signal.throwIfAborted();
        const task = getDocument({ data, enableXfa: false, stopAtErrors: false });
        close = () => void task.destroy();
        return task.promise;
      })
      .then((opened) => !signal.aborted && setDocument(opened))
      .catch((error: unknown) => {
        if (signal.aborted) return;
        const locked = error instanceof Error && error.name === "PasswordException";
        setFailed(locked ? "password" : "invalid");
      });
    return () => {
      controller.abort();
      close();
    };
  }, [transport, execId]);
  if (failed) {
    return (
      <p role="alert" className="p-3 text-danger">
        {t(failed === "password" ? "preview-pdf-locked" : "preview-pdf-failed")}
      </p>
    );
  }
  if (!document) return <p className="p-3 text-fg-muted">{t("request-response-loading-body")}</p>;
  return (
    <div
      className="flex h-full flex-col items-center gap-3 overflow-auto bg-bg-subtle p-3"
      tabIndex={0}
      role="region"
      aria-label={t("preview-pdf-pages", { count: document.numPages })}
    >
      {Array.from({ length: document.numPages }, (_, i) => (
        <Page key={i} document={document} number={i + 1} />
      ))}
    </div>
  );
}

function Page({ document, number }: { document: PDFDocumentProxy; number: number }) {
  const { t } = useApp().i18n;
  const canvas = useRef<HTMLCanvasElement>(null);
  const [near, setNear] = useState(false);
  const [text, setText] = useState("");
  useEffect(() => {
    const observer = new IntersectionObserver(([entry]) => entry?.isIntersecting && setNear(true), {
      rootMargin: "600px",
    });
    observer.observe(canvas.current!);
    return () => observer.disconnect();
  }, []);
  useEffect(() => {
    if (!near) return;
    let live = true;
    let stop = () => {};
    const draw = async () => {
      const page = await document.getPage(number);
      const element = canvas.current;
      if (!live || !element) return;
      const width = Math.min(element.parentElement!.clientWidth - 24, 900);
      const natural = page.getViewport({ scale: 1 });
      const ratio = Math.min(devicePixelRatio || 1, 2);
      const viewport = page.getViewport({ scale: (width / natural.width) * ratio });
      element.width = viewport.width;
      element.height = viewport.height;
      const task = page.render({ canvas: element, viewport });
      stop = () => task.cancel();
      await task.promise;
      const { items } = await page.getTextContent();
      if (live) setText(items.map((item) => ("str" in item ? item.str : "")).join(" "));
    };
    // Une page illisible reste blanche ; les autres se lisent.
    draw().catch(() => {});
    return () => {
      live = false;
      stop();
    };
  }, [document, number, near]);
  return (
    <>
      <canvas
        ref={canvas}
        role="img"
        aria-label={t("preview-pdf-page", { number })}
        className="aspect-[1/1.414] w-full max-w-225 shrink-0 bg-white shadow-raised"
        style={near ? { aspectRatio: "auto" } : undefined}
      />
      {text && <p className="sr-only">{text}</p>}
    </>
  );
}
