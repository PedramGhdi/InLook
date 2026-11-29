import type { MessageRow } from "../lib/api";
import { isoDate, readerDate, senderLabel } from "../lib/format";

export function Reader({ message }: { message: MessageRow | null }) {
  if (message === null) {
    return (
      <section className="reader" aria-label="Reading pane">
        <div className="drag" data-tauri-drag-region />
        <div className="state">
          <strong>Nothing selected.</strong>
          <span>Pick a message, or move through the list with j and k.</span>
        </div>
      </section>
    );
  }
  return (
    <section className="reader" aria-label="Reading pane">
      <div className="drag" data-tauri-drag-region />
      <article>
        <h1 dir="auto">{message.subject || "(no subject)"}</h1>
        <div className="meta">
          <span className="sender" dir="auto">
            {senderLabel(message.from_name, message.from_addr)}
          </span>
          {message.from_addr && message.from_name ? <span className="addr">{message.from_addr}</span> : null}
          <time dateTime={isoDate(message.date)}>{readerDate(message.date)}</time>
        </div>
        <p className="body" dir="auto">
          {message.preview}
        </p>
        <p className="note">Preview only. The full message isn’t loaded yet.</p>
      </article>
    </section>
  );
}
