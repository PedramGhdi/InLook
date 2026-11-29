import type { AccountView } from "../bindings";
import type { Mailbox } from "../lib/api";
import { mailboxLabel } from "../lib/format";

interface Props {
  accounts: AccountView[];
  onAddAccount: () => void;
  mailboxes: Mailbox[] | null;
  current: string | null;
  onOpen: (name: string) => void;
}

export function Sidebar({ accounts, onAddAccount, mailboxes, current, onOpen }: Props) {
  return (
    <nav className="sidebar" aria-label="Mailboxes">
      <div className="drag" data-tauri-drag-region />
      <div className="wordmark" data-tauri-drag-region>
        InLook
      </div>
      <div className="nav-group">
        <h2>Mailboxes</h2>
        {mailboxes === null ? null : mailboxes.length === 0 ? (
          <p className="sidebar-note">No mail on this device yet.</p>
        ) : (
          mailboxes.map((m) => (
            <button
              key={m.name}
              type="button"
              className="mailbox"
              aria-current={m.name === current}
              onClick={() => onOpen(m.name)}
            >
              <span>{mailboxLabel(m.name)}</span>
              <span className="count">{m.messages.toLocaleString()}</span>
            </button>
          ))
        )}
      </div>
      <div className="nav-group">
        <h2>Accounts</h2>
        {accounts.map((a) => (
          <p key={a.id} className="account" title={a.email}>
            {a.email}
          </p>
        ))}
        <button type="button" className="mailbox mailbox--add" onClick={onAddAccount}>
          Add account
        </button>
      </div>
    </nav>
  );
}
