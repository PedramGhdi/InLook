import { useVirtualizer } from "@tanstack/react-virtual";
import { useEffect, useRef } from "react";
import type { MessageRow } from "../lib/api";
import { isoDate, listDate, senderLabel } from "../lib/format";
import type { ListState } from "../lib/useMessages";

const ROW_HEIGHT = 76;

interface Props {
  state: ListState;
  emptyText: string;
  selectedId: number | null;
  onSelect: (row: MessageRow) => void;
  onEndReached: () => void;
  onRetry: () => void;
  listRef: React.RefObject<HTMLDivElement | null>;
}

export function MessageList({ state, emptyText, selectedId, onSelect, onEndReached, onRetry, listRef }: Props) {
  const items = state.kind === "ready" ? state.items : [];
  const virtualizer = useVirtualizer({
    count: items.length,
    getScrollElement: () => listRef.current,
    estimateSize: () => ROW_HEIGHT,
    overscan: 8,
  });
  const virtualRows = virtualizer.getVirtualItems();
  const lastIndex = virtualRows.at(-1)?.index ?? -1;
  const endHandler = useRef(onEndReached);
  endHandler.current = onEndReached;

  useEffect(() => {
    if (items.length > 0 && lastIndex >= items.length - 20) endHandler.current();
  }, [lastIndex, items.length]);

  const selectedIndex = items.findIndex((row) => row.id === selectedId);
  useEffect(() => {
    if (selectedIndex >= 0) virtualizer.scrollToIndex(selectedIndex, { align: "auto" });
  }, [selectedIndex, virtualizer]);

  if (state.kind === "loading") {
    return (
      <div className="list" aria-busy="true" aria-label="Loading messages">
        {Array.from({ length: 8 }, (_, i) => (
          <div className="skeleton-row" key={i}>
            <span />
            <span />
            <span />
          </div>
        ))}
      </div>
    );
  }

  if (state.kind === "error") {
    return (
      <div className="state" role="alert">
        <strong>Couldn’t load messages.</strong>
        <span>{state.message}</span>
        <button type="button" className="btn" onClick={onRetry}>
          Try again
        </button>
      </div>
    );
  }

  if (items.length === 0) {
    return (
      <div className="state">
        <strong>{emptyText}</strong>
      </div>
    );
  }

  return (
    <div
      className="list"
      ref={listRef}
      role="listbox"
      aria-label="Messages"
      aria-activedescendant={selectedId === null ? undefined : `msg-${selectedId}`}
      tabIndex={0}
    >
      <div className="list-inner" style={{ height: virtualizer.getTotalSize() }}>
        {virtualRows.map((v) => {
          const row = items[v.index];
          if (row === undefined) return null;
          return (
            <div
              key={row.id}
              id={`msg-${row.id}`}
              className="row"
              role="option"
              aria-selected={row.id === selectedId}
              style={{ transform: `translateY(${v.start}px)` }}
              onMouseDown={() => onSelect(row)}
            >
              <span className="from" dir="auto">
                {senderLabel(row.from_name, row.from_addr)}
              </span>
              <time className="date" dateTime={isoDate(row.date)}>
                {listDate(row.date)}
              </time>
              <span className="subject" dir="auto">
                {row.subject || "(no subject)"}
              </span>
              <span className="preview" dir="auto">
                {row.preview}
              </span>
            </div>
          );
        })}
      </div>
    </div>
  );
}
