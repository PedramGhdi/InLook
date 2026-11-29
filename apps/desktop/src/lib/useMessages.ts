import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, PAGE_SIZE, type MessageRow, type PageCursor } from "./api";

export type ListState =
  | { kind: "loading" }
  | { kind: "error"; message: string }
  | { kind: "ready"; items: MessageRow[]; hasMore: boolean };

/** Pages through a mailbox newest first. `loadMore` is safe to call repeatedly. */
export function useMailbox(mailbox: string | null) {
  const [state, setState] = useState<ListState>({ kind: "loading" });
  const cursor = useRef<PageCursor | null>(null);
  const inFlight = useRef(false);
  const generation = useRef(0);

  /** `refresh` keeps the current rows on screen until the new page arrives. */
  const fetchPage = useCallback(
    async (reset: boolean, refresh = false) => {
      if (mailbox === null) {
        setState({ kind: "ready", items: [], hasMore: false });
        return;
      }
      if (inFlight.current) return;
      inFlight.current = true;
      const gen = reset ? ++generation.current : generation.current;
      if (reset) {
        cursor.current = null;
        if (!refresh) setState({ kind: "loading" });
      }
      try {
        const page = await api.page(mailbox, cursor.current, PAGE_SIZE);
        if (gen !== generation.current) return;
        cursor.current = page.next;
        setState((prev) => ({
          kind: "ready",
          items: !reset && prev.kind === "ready" ? prev.items.concat(page.items) : page.items,
          hasMore: page.next !== null,
        }));
      } catch (err) {
        if (gen === generation.current) setState({ kind: "error", message: errorMessage(err) });
      } finally {
        inFlight.current = false;
      }
    },
    [mailbox],
  );

  useEffect(() => {
    inFlight.current = false;
    void fetchPage(true);
  }, [fetchPage]);

  const loadMore = useCallback(() => {
    if (state.kind === "ready" && state.hasMore) void fetchPage(false);
  }, [state, fetchPage]);

  const retry = useCallback(() => void fetchPage(true), [fetchPage]);
  const refresh = useCallback(() => void fetchPage(true, true), [fetchPage]);

  return { state, loadMore, retry, refresh };
}

/** Runs a search 120 ms after the user stops typing. An empty query means no search. */
export function useSearch(query: string) {
  const [state, setState] = useState<ListState | null>(null);
  const [attempt, setAttempt] = useState(0);
  const retry = useCallback(() => setAttempt((n) => n + 1), []);

  useEffect(() => {
    const trimmed = query.trim();
    if (trimmed === "") {
      setState(null);
      return;
    }
    let live = true;
    const timer = window.setTimeout(() => {
      api
        .search(trimmed)
        .then((items) => live && setState({ kind: "ready", items, hasMore: false }))
        .catch((err: unknown) => live && setState({ kind: "error", message: errorMessage(err) }));
    }, 120);
    return () => {
      live = false;
      window.clearTimeout(timer);
    };
  }, [query, attempt]);

  return { state, retry };
}
