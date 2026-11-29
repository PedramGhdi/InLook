interface Props {
  total: number | null;
  searching: boolean;
  results: number | null;
  /** True when the search stopped at its limit, so the count is a floor, not a total. */
  capped: boolean;
  mod: string;
  /** A one-off message, such as the result of a sign-in. Shown instead of the count. */
  notice: string | null;
}

export function StatusBar({ total, searching, results, capped, mod, notice }: Props) {
  let text = "";
  if (notice !== null) {
    text = notice;
  } else if (searching && results !== null) {
    text = capped
      ? `First ${results.toLocaleString()} matches`
      : `${results.toLocaleString()} ${results === 1 ? "match" : "matches"}`;
  } else if (total !== null) {
    text = `${total.toLocaleString()} ${total === 1 ? "message" : "messages"} stored on this device`;
  }
  return (
    <footer className="statusbar">
      <span aria-live="polite" title={text}>
        {text}
      </span>
      <span className="hint">
        <kbd>{mod}K</kbd> commands
      </span>
    </footer>
  );
}
