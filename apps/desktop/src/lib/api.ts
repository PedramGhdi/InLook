import { commands, type Mailbox, type MessagePage_Serialize, type MessageRow_Serialize } from "../bindings";

export type MessageRow = MessageRow_Serialize;
export type MessagePage = MessagePage_Serialize;
export type { Mailbox, PageCursor } from "../bindings";

export const PAGE_SIZE = 200;
export const SEARCH_LIMIT = 200;

/** Commands reject with the host's CommandError; anything else is a bug worth showing as is. */
export function errorMessage(err: unknown): string {
  if (typeof err === "object" && err !== null && "message" in err && typeof err.message === "string") {
    return err.message;
  }
  return String(err);
}

export const api = {
  mailboxes: (): Promise<Mailbox[]> => commands.listMailboxes(),
  page: commands.listMessages,
  search: (query: string): Promise<MessageRow[]> => commands.searchMessages(query, SEARCH_LIMIT),
};
