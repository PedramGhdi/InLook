// End-to-end suite. It runs inside the real InLook window (built with the
// `e2e` feature) against a real store, then reports through a Tauri event.
// Run it with `bun run e2e` from apps/desktop.

import { emit } from "@tauri-apps/api/event";

declare global {
  interface Window {
    /** Set by the runner: a local IMAP server and a user with mail waiting. */
    __E2E__?: { imap?: string; user?: string };
  }
}

interface Result {
  name: string;
  ok: boolean;
  ms: number;
  error?: string;
}

interface Report {
  passed: number;
  failed: number;
  results: Result[];
  metrics: Record<string, number>;
}

const results: Result[] = [];
const metrics: Record<string, number> = {};

function fail(message: string): never {
  throw new Error(message);
}

function expect(condition: boolean, message: string): asserts condition {
  if (!condition) fail(message);
}

async function waitFor<T>(what: string, probe: () => T | null | undefined | false, timeoutMs = 5000): Promise<T> {
  const start = performance.now();
  for (;;) {
    const value = probe();
    if (value) return value;
    if (performance.now() - start > timeoutMs) fail(`timed out waiting for ${what}`);
    await new Promise((r) => requestAnimationFrame(r));
  }
}

function $(selector: string): HTMLElement | null {
  return document.querySelector<HTMLElement>(selector);
}

function $$(selector: string): HTMLElement[] {
  return [...document.querySelectorAll<HTMLElement>(selector)];
}

function press(key: string, init: KeyboardEventInit = {}, target: EventTarget = window) {
  target.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init }));
}

/** React tracks input values itself, so set through the native setter and fire input. */
function typeInto(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
  expect(setter !== undefined, "no native value setter");
  setter.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
}

function nextFrame(): Promise<void> {
  return new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
}

const readerTitle = () => $(".reader h1")?.textContent ?? null;
const selectedSubject = () => $('.row[aria-selected="true"] .subject')?.textContent ?? null;
const searchInput = () => $(".search input") as HTMLInputElement | null;

async function test(name: string, body: () => Promise<void>) {
  const start = performance.now();
  try {
    await body();
    results.push({ name, ok: true, ms: performance.now() - start });
  } catch (err) {
    results.push({ name, ok: false, ms: performance.now() - start, error: err instanceof Error ? err.message : String(err) });
  }
}

function signInDialog(): HTMLDialogElement | null {
  const el = $(".signin");
  return el instanceof HTMLDialogElement && el.open ? el : null;
}

function providerButton(name: string): HTMLButtonElement | undefined {
  return $$(".provider").find((b): b is HTMLButtonElement => b instanceof HTMLButtonElement && b.querySelector(".provider__name")?.textContent === name);
}

function field(label: string): HTMLInputElement {
  const input = $$(".signin .field").find((f) => f.querySelector("span")?.textContent === label)?.querySelector("input");
  expect(input instanceof HTMLInputElement, `no field "${label}"`);
  return input;
}

async function fillOtherServer(email: string, host: string, port: string) {
  providerButton("Other mail server")?.click();
  await waitFor("sign-in form", () => $(".signin form"));
  typeInto(field("Email address"), email);
  typeInto(field("App password"), "app-password");
  typeInto(field("IMAP server"), host);
  typeInto(field("Port"), port);
  const plain = $(".signin .check input");
  expect(plain instanceof HTMLInputElement, "no plain-connection checkbox");
  if (!plain.checked) plain.click();
}

async function run() {
  await test("first launch asks for an account", async () => {
    const dialog = await waitFor("sign-in window", signInDialog);
    expect(dialog.querySelector("h2")?.textContent === "Add your mail", "wrong heading");
    for (const name of ["Gmail", "Yahoo Mail", "iCloud Mail", "Fastmail", "Other mail server"]) {
      expect(providerButton(name)?.disabled === false, `${name} should be offered`);
    }
    const outlook = providerButton("Outlook.com");
    expect(outlook?.disabled === true, "Outlook.com should be disabled");
    expect((dialog.textContent ?? "").includes("Microsoft only allows its own sign-in page"), "no reason shown for Outlook.com");
  });

  await test("Gmail asks for an app password and links to make one", async () => {
    providerButton("Gmail")?.click();
    await waitFor("Gmail form", () => $(".signin h2")?.textContent === "Sign in to Gmail");
    const link = $$(".signin .linkish").find((b) => b.textContent === "Create one at Gmail");
    expect(link !== undefined, "no app password link");
    $$(".signin .btn").find((b) => b.textContent === "Back")?.click();
    await waitFor("provider list again", () => providerButton("Gmail"));
  });

  await test("a server that refuses the connection says so", async () => {
    await fillOtherServer("me@example.com", "127.0.0.1", "1");
    $(".signin .btn--primary")?.click();
    const alert = await waitFor("error message", () => $(".signin__error"), 15000);
    expect((alert.textContent ?? "").includes("couldn't reach 127.0.0.1:1"), `error said "${alert.textContent ?? ""}"`);
    expect(signInDialog() !== null, "window should stay open after an error");
    $$(".signin .btn").find((b) => b.textContent === "Back")?.click();
    await waitFor("provider list again", () => providerButton("Gmail"));
  });

  const live = window.__E2E__;
  if (live?.imap && live.user) {
    const { imap, user } = live;
    await test("signs in to a real IMAP server and brings the mail in", async () => {
      const [host = "", port = ""] = imap.split(":");
      await fillOtherServer(user, host, port);
      const t0 = performance.now();
      $(".signin .btn--primary")?.click();
      await waitFor("window to close", () => signInDialog() === null, 20000);
      metrics.sign_in_ms = performance.now() - t0;
      await waitFor("account in sidebar", () => $$(".account").some((a) => a.textContent === user));
      await waitFor("status notice", () => $(".statusbar")?.textContent?.includes(`Signed in as ${user}`));
      await waitFor("new mail at the top", () => $(".row .subject")?.textContent === "Welcome from the test server", 5000);
    });
  } else {
    await test("Not now closes the window until the next launch", async () => {
      $$(".signin .btn").find((b) => b.textContent === "Not now")?.click();
      await waitFor("window closed", () => signInDialog() === null);
    });
  }

  await test("shows the inbox with its message count", async () => {
    const inbox = await waitFor("Inbox in the sidebar", () => $$(".mailbox").find((b) => b.textContent?.startsWith("Inbox")));
    metrics.first_mailbox_ms = performance.now();
    expect(inbox.getAttribute("aria-current") === "true", "Inbox is not the current mailbox");
    const count = Number(inbox.querySelector(".count")?.textContent?.replace(/\D/g, ""));
    const expected = live?.imap ? 50001 : 50000;
    expect(count === expected, `expected ${expected} messages, saw ${count}`);
  });

  await test("renders the newest messages first and keeps the DOM small", async () => {
    const first = await waitFor("first row", () => $(".row .subject"));
    metrics.first_rows_ms = performance.now();
    const top = live?.imap ? "Welcome from the test server" : "#0";
    expect(first.textContent?.endsWith(top) === true, `first row is ${first.textContent ?? "empty"}`);
    const rendered = $$(".row").length;
    expect(rendered > 5 && rendered < 60, `virtual list rendered ${rendered} rows`);
  });

  await test("j and k move the selection and open the message", async () => {
    const order = await waitFor("rows to read", () => {
      const subjects = $$(".row .subject").map((el) => el.textContent ?? "");
      return subjects.length > 2 ? subjects : null;
    });
    const [first = "", second = ""] = order;
    press("j");
    await waitFor("reader after j", () => readerTitle() === first);
    const t0 = performance.now();
    press("j");
    await waitFor("second message", () => readerTitle() === second);
    metrics.open_next_message_ms = performance.now() - t0;
    expect(selectedSubject() === second, "row selection did not follow");
    press("k");
    await waitFor("back to first", () => readerTitle() === first);
  });

  await test("clicking a row opens it", async () => {
    const third = $$(".row")[2];
    const subject = third?.querySelector(".subject")?.textContent ?? "";
    expect(third !== undefined && subject !== "", "third row not rendered");
    third.dispatchEvent(new MouseEvent("mousedown", { bubbles: true }));
    await waitFor("reader shows the third row", () => readerTitle() === subject);
    expect(getComputedStyle(third).cursor === "pointer", "rows should show a pointer cursor");
  });

  await test("scrolling to the end loads the next page", async () => {
    const list = await waitFor("list", () => $(".list"));
    const inner = await waitFor("list body", () => $(".list-inner"));
    const before = inner.offsetHeight;
    list.scrollTop = list.scrollHeight;
    await waitFor("second page", () => inner.offsetHeight > before && inner.offsetHeight, 5000);
    list.scrollTop = 0;
    await nextFrame();
  });

  await test("search finds prefixes and shows a match count", async () => {
    const input = await waitFor("search field", searchInput);
    const t0 = performance.now();
    typeInto(input, "invo");
    await waitFor("search results", () => $$(".row .subject").length > 0 && $$(".row .subject").every((s) => s.textContent?.startsWith("Invoice")));
    metrics.search_results_ms = performance.now() - t0;
    const status = $(".statusbar")?.textContent ?? "";
    expect(/\d+ match/.test(status), `status bar says "${status}"`);
  });

  await test("Persian search returns right-to-left rows", async () => {
    const input = await waitFor("search field", searchInput);
    typeInto(input, "جلسه");
    const subject = await waitFor("Persian result", () => $$(".row .subject").find((s) => s.textContent?.includes("جلسه")));
    expect(subject.getAttribute("dir") === "auto", "subject should pick its own direction");
    expect(getComputedStyle(subject).direction === "rtl", `direction is ${getComputedStyle(subject).direction}`);
  });

  await test("a query with no hits shows the empty state", async () => {
    const input = await waitFor("search field", searchInput);
    typeInto(input, "zzqxnotaword");
    await waitFor("empty state", () => $(".state strong")?.textContent?.startsWith("Nothing matches"));
  });

  await test("Escape clears the search and returns to the inbox", async () => {
    const input = await waitFor("search field", searchInput);
    input.focus();
    press("Escape", {}, input);
    await waitFor("inbox again", () => input.value === "" && $$(".row").length > 5 && !($(".statusbar")?.textContent ?? "").includes("match"));
  });

  await test("command palette runs a command", async () => {
    press("k", { metaKey: true });
    const dialog = await waitFor("palette", () => {
      const el = $(".palette");
      return el instanceof HTMLDialogElement && el.open ? el : null;
    });
    const field = dialog.querySelector<HTMLInputElement>(".palette-input");
    expect(field !== null, "palette has no input");
    typeInto(field, "hide side");
    await waitFor("one match", () => $$(".palette-item").length === 1);
    press("Enter", {}, field);
    await waitFor("sidebar hidden", () => $(".sidebar") === null);
    expect(!dialog.open, "palette should close after running");
  });

  await test("Cmd+B brings the sidebar back", async () => {
    press("b", { metaKey: true });
    await waitFor("sidebar shown", () => $(".sidebar"));
  });

  await test("slash focuses search", async () => {
    press("/");
    await waitFor("search focused", () => document.activeElement === searchInput());
    searchInput()?.blur();
  });

  const nav = performance.getEntriesByType("navigation")[0];
  if (nav instanceof PerformanceNavigationTiming) metrics.dom_content_loaded_ms = nav.domContentLoadedEventEnd;

  const failed = results.filter((r) => !r.ok).length;
  const report: Report = { passed: results.length - failed, failed, results, metrics };
  await emit("e2e:done", report);
}

void run();
