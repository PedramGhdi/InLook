import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { commands as host, type AccountView } from "./bindings";
import { CommandPalette, type Command } from "./components/CommandPalette";
import { SignIn } from "./components/SignIn";
import { MessageList } from "./components/MessageList";
import { Reader } from "./components/Reader";
import { Sidebar } from "./components/Sidebar";
import { StatusBar } from "./components/StatusBar";
import { api, errorMessage, SEARCH_LIMIT, type Mailbox, type MessageRow } from "./lib/api";
import { mailboxLabel } from "./lib/format";
import { useMailbox, useSearch, type ListState } from "./lib/useMessages";

const IS_MAC = /Mac/.test(navigator.userAgent);
export const MOD = IS_MAC ? "⌘" : "Ctrl+";

function isTyping(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && (target.isContentEditable || ["INPUT", "TEXTAREA"].includes(target.tagName));
}

export default function App() {
  const [mailboxes, setMailboxes] = useState<Mailbox[] | null>(null);
  const [mailboxError, setMailboxError] = useState<string | null>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const [query, setQuery] = useState("");
  const [selected, setSelected] = useState<MessageRow | null>(null);
  const [sidebarOpen, setSidebarOpen] = useState(true);
  const [paletteOpen, setPaletteOpen] = useState(false);
  const [accounts, setAccounts] = useState<AccountView[] | null>(null);
  const [signInOpen, setSignInOpen] = useState(false);
  const [notice, setNotice] = useState<string | null>(null);
  const searchRef = useRef<HTMLInputElement>(null);
  const listRef = useRef<HTMLDivElement>(null);

  const loadMailboxes = useCallback(() => {
    setMailboxError(null);
    api
      .mailboxes()
      .then((boxes) => {
        setMailboxes(boxes);
        setCurrent((cur) => cur ?? boxes.find((b) => b.name.toUpperCase() === "INBOX")?.name ?? boxes[0]?.name ?? null);
      })
      .catch((err: unknown) => setMailboxError(errorMessage(err)));
  }, []);

  useEffect(loadMailboxes, [loadMailboxes]);

  // Like any mail app, the first launch asks for an account. "Not now" lasts until the next launch.
  useEffect(() => {
    host.listAccounts().then(
      (list) => {
        setAccounts(list);
        if (list.length === 0) setSignInOpen(true);
      },
      (err: unknown) => setNotice(`Couldn’t read accounts: ${errorMessage(err)}`),
    );
  }, []);


  const mailbox = useMailbox(current);
  const { refresh: refreshMailbox } = mailbox;

  // Typing a search replaces any notice with the match count.
  useEffect(() => {
    if (query !== "") setNotice(null);
  }, [query]);

  useEffect(() => {
    if (notice === null) return;
    const timer = window.setTimeout(() => setNotice(null), 8000);
    return () => window.clearTimeout(timer);
  }, [notice]);

  const onAdded = useCallback(
    (result: { account: AccountView; imported: number }) => {
      setAccounts((list) => [...(list ?? []).filter((a) => a.id !== result.account.id), result.account]);
      setSignInOpen(false);
      const n = result.imported;
      setNotice(`Signed in as ${result.account.email}. ${n.toLocaleString()} ${n === 1 ? "message" : "messages"} brought in.`);
      loadMailboxes();
      refreshMailbox();
    },
    [loadMailboxes, refreshMailbox],
  );
  const search = useSearch(query);
  const searching = query.trim() !== "";
  const listState: ListState = searching
    ? (search.state ?? { kind: "loading" })
    : mailboxError !== null
      ? { kind: "error", message: `Couldn’t read mailboxes: ${mailboxError}` }
      : mailbox.state;
  const rows = listState.kind === "ready" ? listState.items : [];

  const move = useCallback(
    (step: 1 | -1) => {
      if (rows.length === 0) return;
      const index = rows.findIndex((r) => r.id === selected?.id);
      const next = rows[index < 0 ? 0 : Math.min(Math.max(index + step, 0), rows.length - 1)];
      if (next) setSelected(next);
    },
    [rows, selected],
  );

  const focusSearch = useCallback(() => {
    searchRef.current?.focus();
    searchRef.current?.select();
  }, []);

  const openMailbox = useCallback((name: string) => {
    setQuery("");
    setSelected(null);
    setCurrent(name);
  }, []);

  const commands = useMemo<Command[]>(() => {
    const list: Command[] = [
      { id: "search", title: "Search mail", keys: "/", run: () => window.setTimeout(focusSearch) },
      { id: "next", title: "Next message", keys: "j", run: () => move(1) },
      { id: "prev", title: "Previous message", keys: "k", run: () => move(-1) },
      { id: "sidebar", title: sidebarOpen ? "Hide sidebar" : "Show sidebar", keys: `${MOD}B`, run: () => setSidebarOpen((o) => !o) },
    ];
    list.push({ id: "add-account", title: "Add account", run: () => setSignInOpen(true) });
    if (searching) list.push({ id: "clear", title: "Clear search", keys: "Esc", run: () => setQuery("") });
    for (const m of mailboxes ?? []) {
      list.push({ id: `go-${m.name}`, title: `Go to ${mailboxLabel(m.name)}`, run: () => openMailbox(m.name) });
    }
    return list;
  }, [focusSearch, move, sidebarOpen, searching, mailboxes, openMailbox]);

  // A native app has no "Reload" or "Inspect" menu. Text stays editable and copyable.
  useEffect(() => {
    if (import.meta.env.DEV) return;
    const onMenu = (e: MouseEvent) => {
      const keep = e.target instanceof Element && e.target.closest("input, textarea, .reader article");
      if (!keep) e.preventDefault();
    };
    window.addEventListener("contextmenu", onMenu);
    return () => window.removeEventListener("contextmenu", onMenu);
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const mod = e.metaKey || e.ctrlKey;
      if (mod && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPaletteOpen((o) => !o);
        return;
      }
      if (mod && e.key.toLowerCase() === "b") {
        e.preventDefault();
        setSidebarOpen((o) => !o);
        return;
      }
      if (paletteOpen || signInOpen) return;
      // Browser shortcuts that make no sense in a mail window: reload, print, find in page.
      if (e.key === "F5" || (mod && ["r", "p", "f"].includes(e.key.toLowerCase()))) {
        e.preventDefault();
        if (mod && e.key.toLowerCase() === "f") focusSearch();
        return;
      }
      if (e.key === "Escape" && (searching || document.activeElement === searchRef.current)) {
        setQuery("");
        searchRef.current?.blur();
        listRef.current?.focus();
        return;
      }
      if (isTyping(e.target) || mod || e.altKey) return;
      if (e.key === "/") {
        e.preventDefault();
        focusSearch();
      } else if (e.key === "j" || e.key === "ArrowDown") {
        e.preventDefault();
        move(1);
      } else if (e.key === "k" || e.key === "ArrowUp") {
        e.preventDefault();
        move(-1);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [paletteOpen, signInOpen, focusSearch, move, searching]);

  const total = mailboxes?.reduce((sum, m) => sum + m.messages, 0) ?? null;
  const emptyText = searching ? `Nothing matches “${query.trim()}”.` : "No mail here yet.";
  const results = searching && search.state?.kind === "ready" ? search.state.items.length : null;

  return (
    <div className="app" data-sidebar={sidebarOpen ? "open" : "closed"}>
      <div className="shell">
        {sidebarOpen ? (
          <Sidebar
            accounts={accounts ?? []}
            onAddAccount={() => setSignInOpen(true)}
            mailboxes={mailboxes}
            current={current}
            onOpen={openMailbox}
          />
        ) : null}
        <section className="list-pane" aria-label={current ? mailboxLabel(current) : "Messages"}>
          <div className="search" data-tauri-drag-region>
            <label>
              <span className="visually-hidden">Search mail</span>
              <input
                ref={searchRef}
                type="search"
                placeholder="Search mail"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                spellCheck={false}
              />
            </label>
          </div>
          <MessageList
            state={listState}
            emptyText={emptyText}
            selectedId={selected?.id ?? null}
            onSelect={setSelected}
            onEndReached={searching ? () => undefined : mailbox.loadMore}
            onRetry={searching ? search.retry : mailboxError !== null ? loadMailboxes : mailbox.retry}
            listRef={listRef}
          />
        </section>
        <Reader message={selected} />
      </div>
      <StatusBar
        total={total}
        searching={searching}
        results={results}
        capped={results !== null && results >= SEARCH_LIMIT}
        mod={MOD}
        notice={notice}
      />
      <SignIn
        open={signInOpen}
        firstRun={accounts !== null && accounts.length === 0}
        onClose={() => setSignInOpen(false)}
        onAdded={onAdded}
      />
      <CommandPalette open={paletteOpen} commands={commands} onClose={() => setPaletteOpen(false)} />
    </div>
  );
}
