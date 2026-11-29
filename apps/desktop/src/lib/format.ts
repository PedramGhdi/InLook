const time = new Intl.DateTimeFormat(undefined, { hour: "2-digit", minute: "2-digit" });
const dayMonth = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
const full = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short", year: "numeric" });
const long = new Intl.DateTimeFormat(undefined, { dateStyle: "full", timeStyle: "short" });

/** List date: the time for today, day and month for this year, otherwise the full date. */
export function listDate(unixSeconds: number | null, now: Date = new Date()): string {
  if (unixSeconds === null) return "";
  const date = new Date(unixSeconds * 1000);
  if (date.toDateString() === now.toDateString()) return time.format(date);
  if (date.getFullYear() === now.getFullYear()) return dayMonth.format(date);
  return full.format(date);
}

export function readerDate(unixSeconds: number | null): string {
  return unixSeconds === null ? "" : long.format(new Date(unixSeconds * 1000));
}

export function mailboxLabel(name: string): string {
  return name.toUpperCase() === "INBOX" ? "Inbox" : name;
}

export function senderLabel(name: string | null, addr: string | null): string {
  return name?.trim() || addr?.trim() || "Unknown sender";
}

export function isoDate(unixSeconds: number | null): string | undefined {
  return unixSeconds === null ? undefined : new Date(unixSeconds * 1000).toISOString();
}
