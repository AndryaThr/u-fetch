// Pilote de la vraie application de bureau, sans dépendance : protocole DevTools de
// WebView2 sous Windows, WebDriver de WebKitGTK sous Linux. La souris et le clavier
// sont simulés dans la page : aucune fenêtre ne prend le focus.
import { spawn } from "node:child_process";
import { once } from "node:events";
import { existsSync, readFileSync } from "node:fs";
import { createServer } from "node:net";
import { join } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const WAIT = 20_000;

/** Répète `attempt` jusqu'à une valeur vraie. */
export async function until(what, attempt, limit = WAIT) {
  const end = Date.now() + limit;
  let last;
  for (;;) {
    try {
      const value = await attempt();
      if (value) return value;
    } catch (error) {
      last = error;
    }
    if (Date.now() > end) throw new Error(`rien au bout de ${limit} ms : ${what}`, { cause: last });
    await sleep(50);
  }
}

/** Touches : nom, code clavier de Windows, code WebDriver. */
const KEYS = {
  Enter: [13, "\uE007", "\r"],
  Escape: [27, "\uE00C"],
  Tab: [9, "\uE004"],
  Control: [17, "\uE009"],
};

/** WebView2 par son port DevTools, écrit dans le dossier de données du moteur. */
async function devtools(app, env, dir) {
  const data = join(dir, "webview");
  const child = spawn(app, {
    env: {
      ...env,
      WEBVIEW2_USER_DATA_FOLDER: data,
      WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS: "--remote-debugging-port=0",
    },
    stdio: "ignore",
  });
  const file = join(data, "EBWebView/DevToolsActivePort");
  const page = await until("page de l'application", async () => {
    if (child.exitCode !== null) throw new Error("l'application s'est arrêtée");
    if (!existsSync(file)) return;
    const [port] = readFileSync(file, "utf8").split("\n");
    const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
    return targets.find((target) => target.type === "page");
  });
  const socket = new WebSocket(page.webSocketDebuggerUrl);
  await once(socket, "open");
  let last = 0;
  const waiting = new Map();
  const problems = [];
  socket.addEventListener("message", ({ data: text }) => {
    const message = JSON.parse(text);
    if (message.method === "Runtime.exceptionThrown")
      problems.push(message.params.exceptionDetails.exception?.description ?? "exception");
    waiting.get(message.id)?.(message);
    waiting.delete(message.id);
  });
  const call = async (method, params = {}) => {
    const id = ++last;
    const reply = await new Promise((done) => {
      waiting.set(id, done);
      socket.send(JSON.stringify({ id, method, params }));
    });
    if (reply.error) throw new Error(`${method} : ${reply.error.message}`);
    return reply.result;
  };
  await call("Runtime.enable");
  const key = (type, name, modifiers = 0) => {
    const [windowsVirtualKeyCode, , text] = KEYS[name] ?? [name.toUpperCase().charCodeAt(0)];
    return call("Input.dispatchKeyEvent", {
      type,
      key: name,
      code: KEYS[name] ? name : `Key${name.toUpperCase()}`,
      windowsVirtualKeyCode,
      modifiers,
      ...(type === "keyDown" && !modifiers && text && { text }),
    });
  };
  return {
    problems,
    async evaluate(body, ...args) {
      const { result, exceptionDetails } = await call("Runtime.evaluate", {
        expression: `(${body})(...${JSON.stringify(args)})`,
        awaitPromise: true,
        returnByValue: true,
      });
      if (exceptionDetails) throw new Error(exceptionDetails.exception?.description);
      return result.value;
    },
    async click(x, y, { double = false, right = false } = {}) {
      const button = right ? "right" : "left";
      await call("Input.dispatchMouseEvent", { type: "mouseMoved", x, y });
      for (const clickCount of double ? [1, 2] : [1])
        for (const type of ["mousePressed", "mouseReleased"])
          await call("Input.dispatchMouseEvent", { type, x, y, button, clickCount });
    },
    type: (text) => call("Input.insertText", { text }),
    async press(...names) {
      const modifiers = names.length > 1 ? 2 : 0;
      for (const name of names) await key("keyDown", name, modifiers);
      for (const name of names.toReversed()) await key("keyUp", name, modifiers);
    },
    async screenshot() {
      const { data: image } = await call("Page.captureScreenshot");
      return Buffer.from(image, "base64");
    },
    async close() {
      const over = once(child, "exit");
      // `Browser.close` laisse l'application enregistrer son état, comme la croix.
      await call("Browser.close").catch(() => {});
      await Promise.race([over, sleep(5_000)]);
      if (child.exitCode === null) {
        child.kill();
        await over;
      }
    },
  };
}

export async function freePort() {
  const server = createServer().listen(0, "127.0.0.1");
  await once(server, "listening");
  const { port } = server.address();
  server.close();
  return port;
}

/** WebKitGTK par `WebKitWebDriver`, qui lance l'application. */
async function webdriver(app, env) {
  const port = await freePort();
  const child = spawn("WebKitWebDriver", [`--port=${port}`, "--host=127.0.0.1"], {
    env: { ...env, TAURI_AUTOMATION: "true", TAURI_WEBVIEW_AUTOMATION: "true" },
    stdio: "ignore",
    // Un groupe à part : l'application s'arrête avec le pilote.
    detached: true,
  });
  const request = async (method, path, body) => {
    const response = await fetch(`http://127.0.0.1:${port}${path}`, {
      method,
      body: body && JSON.stringify(body),
    });
    const { value } = await response.json();
    if (!response.ok) throw new Error(`${path} : ${value.error} ${value.message}`);
    return value;
  };
  await until("WebKitWebDriver", () => request("GET", "/status"));
  const { sessionId } = await request("POST", "/session", {
    capabilities: {
      alwaysMatch: { "webkitgtk:browserOptions": { binary: app, args: [] } },
    },
  });
  const session = (method, path, body) => request(method, `/session/${sessionId}${path}`, body);
  const act = (type, id, actions) =>
    session("POST", "/actions", { actions: [{ type, id, actions }] });
  const code = (name) => KEYS[name]?.[1] ?? name;
  return {
    problems: [],
    evaluate: (body, ...args) =>
      session("POST", "/execute/sync", { script: `return (${body})(...arguments)`, args }),
    click(x, y, { double = false, right = false } = {}) {
      const button = right ? 2 : 0;
      const once = [
        { type: "pointerDown", button },
        { type: "pointerUp", button },
      ];
      return act("pointer", "mouse", [
        { type: "pointerMove", x: Math.round(x), y: Math.round(y), duration: 0 },
        ...once,
        ...(double ? once : []),
      ]);
    },
    type: (text) =>
      act(
        "key",
        "keyboard",
        [...text].flatMap((value) => [
          { type: "keyDown", value },
          { type: "keyUp", value },
        ]),
      ),
    press: (...names) =>
      act("key", "keyboard", [
        ...names.map((name) => ({ type: "keyDown", value: code(name) })),
        ...names.toReversed().map((name) => ({ type: "keyUp", value: code(name) })),
      ]),
    screenshot: async () => Buffer.from(await session("GET", "/screenshot"), "base64"),
    async close() {
      await session("DELETE", "").catch(() => {});
      const over = once(child, "exit");
      process.kill(-child.pid);
      await over;
    },
  };
}

/** Dans la page : centre de l'élément visible de ce rôle et de ce nom. */
const locate = (role, name, exact) => {
  const selectors = {
    button: "button, [role=button]",
    textbox: "input:not([type=checkbox]), textarea, [contenteditable=true]",
    checkbox: "input[type=checkbox], [role=checkbox]",
  };
  const clean = (text) => (text ?? "").replace(/\s+/g, " ").trim();
  const dialogs = document.querySelectorAll("[role=dialog], [role=alertdialog]");
  // Un dialogue ouvert rend le reste inerte.
  const scope = role === "menuitem" ? document : ([...dialogs].at(-1) ?? document);
  for (const element of scope.querySelectorAll(selectors[role] ?? `[role=${role}]`)) {
    const labels = [...(element.labels ?? [])].map((label) => label.textContent);
    const texts = [element.getAttribute("aria-label"), ...labels, element.placeholder];
    if (!texts.some(Boolean)) texts.push(element.textContent);
    const found = texts.map(clean).some((text) => (exact ? text === name : text.includes(name)));
    if (!found || element.disabled || !element.checkVisibility()) continue;
    element.scrollIntoView({ block: "nearest" });
    const { x, y, width, height } = element.getBoundingClientRect();
    if (width && height) return { x: x + width / 2, y: y + height / 2 };
  }
  return null;
};

/** Lance `app` avec ses données dans `dir`, et rend de quoi la piloter. */
export async function launch(app, dir, env = process.env) {
  const page = await (process.platform === "win32" ? devtools : webdriver)(app, env, dir);
  const find = (role, name, exact = true) =>
    until(`${role} « ${name} »`, () => page.evaluate(locate, role, name, exact));
  const click = async (role, name, { exact, ...options } = {}) => {
    const { x, y } = await find(role, name, exact);
    await page.click(x, y, options);
  };
  return {
    ...page,
    find,
    click,
    async fill(name, text) {
      await click("textbox", name);
      await page.press("Control", "a");
      await page.type(text);
    },
    see: (text, limit) =>
      until(
        `texte « ${text} »`,
        () => page.evaluate((wanted) => document.body.innerText.includes(wanted), text),
        limit,
      ),
  };
}
