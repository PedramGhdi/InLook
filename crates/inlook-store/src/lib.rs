//! Local storage. Every read the UI makes is answered from here, never from
//! the network. SQLite runs in WAL mode so sync can write while the UI reads.

use std::path::Path;

use rusqlite::{Connection, params};
mod schema;

#[derive(Debug, thiserror::Error)]
pub enum StoreError {
    #[error("database error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("database schema version {found} is newer than this build supports ({supported})")]
    SchemaTooNew { found: i64, supported: i64 },
}

pub type Result<T> = std::result::Result<T, StoreError>;

/// Messages that belong to no account, such as a generated test corpus.
pub const LOCAL_ACCOUNT: i64 = 0;

/// A message as the sync layer hands it over.
#[derive(Debug, Clone)]
pub struct NewMessage<'a> {
    pub account_id: i64,
    pub mailbox: &'a str,
    pub uid: u32,
    pub message_id: Option<&'a str>,
    pub subject: &'a str,
    pub from_name: Option<&'a str>,
    pub from_addr: Option<&'a str>,
    pub date: Option<i64>,
    pub preview: &'a str,
}

/// One row of the message list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListItem {
    pub id: i64,
    pub subject: String,
    pub from_name: Option<String>,
    pub from_addr: Option<String>,
    pub date: Option<i64>,
    pub preview: String,
}

/// Position in the list, newest first. Pass the cursor from one page to get the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cursor {
    pub date: i64,
    pub id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<ListItem>,
    pub next: Option<Cursor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewAccount<'a> {
    pub email: &'a str,
    pub provider: &'a str,
    pub imap_host: &'a str,
    pub imap_port: u16,
    pub security: &'a str,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Account {
    pub id: i64,
    pub email: String,
    pub provider: String,
    pub imap_host: String,
    pub imap_port: u16,
    pub security: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MailboxCount {
    pub name: String,
    pub messages: i64,
}

pub struct Store {
    conn: Connection,
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Self> {
        conn.pragma_update(None, "journal_mode", "WAL")?;
        conn.pragma_update(None, "synchronous", "NORMAL")?;
        conn.pragma_update(None, "foreign_keys", "ON")?;
        schema::migrate(&conn)?;
        Ok(Self { conn })
    }

    /// Inserts a message, or updates it if this mailbox already has the UID.
    /// Returns the row id.
    pub fn upsert_message(&self, m: &NewMessage<'_>) -> Result<i64> {
        let id = self.conn.query_row(
            "INSERT INTO messages (account_id, mailbox, uid, message_id, subject, from_name, from_addr, date, preview)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (account_id, mailbox, uid) DO UPDATE SET
               message_id = excluded.message_id, subject = excluded.subject,
               from_name = excluded.from_name, from_addr = excluded.from_addr,
               date = excluded.date, preview = excluded.preview
             RETURNING id",
            params![
                m.account_id,
                m.mailbox,
                m.uid,
                m.message_id,
                m.subject,
                m.from_name,
                m.from_addr,
                m.date,
                m.preview
            ],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    /// Returns up to `limit` messages of a mailbox, newest first, starting after `after`.
    pub fn list_page(&self, mailbox: &str, after: Option<Cursor>, limit: u32) -> Result<Page> {
        let (date, id) = after.map_or((i64::MAX, i64::MAX), |c| (c.date, c.id));
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, subject, from_name, from_addr, date, preview FROM messages
             WHERE mailbox = ?1 AND (coalesce(date, 0), id) < (?2, ?3)
             ORDER BY coalesce(date, 0) DESC, id DESC
             LIMIT ?4",
        )?;
        let items = stmt
            .query_map(params![mailbox, date, id, limit], list_item)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let next = if items.len() == limit as usize {
            items.last().map(|last| Cursor {
                date: last.date.unwrap_or(0),
                id: last.id,
            })
        } else {
            None
        };
        Ok(Page { items, next })
    }

    /// Full-text search over subject, sender and preview, best matches first.
    /// Each word is matched as a prefix, so "inv" finds "invoice".
    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<ListItem>> {
        let Some(fts_query) = prefix_query(query) else {
            return Ok(Vec::new());
        };
        let mut stmt = self.conn.prepare_cached(
            "SELECT m.id, m.subject, m.from_name, m.from_addr, m.date, m.preview
             FROM messages_fts f JOIN messages m ON m.id = f.rowid
             WHERE messages_fts MATCH ?1
             ORDER BY bm25(messages_fts)
             LIMIT ?2",
        )?;
        let rows = stmt
            .query_map(params![fts_query, limit], list_item)?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Saves an account and returns its id. Adding an address twice updates it.
    pub fn upsert_account(&self, a: &NewAccount<'_>) -> Result<i64> {
        let id = self.conn.query_row(
            "INSERT INTO accounts (email, provider, imap_host, imap_port, security)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT (email) DO UPDATE SET
               provider = excluded.provider, imap_host = excluded.imap_host,
               imap_port = excluded.imap_port, security = excluded.security
             RETURNING id",
            params![a.email, a.provider, a.imap_host, a.imap_port, a.security],
            |row| row.get(0),
        )?;
        Ok(id)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        let mut stmt = self.conn.prepare_cached(
            "SELECT id, email, provider, imap_host, imap_port, security FROM accounts ORDER BY id",
        )?;
        let rows = stmt
            .query_map([], |row| {
                Ok(Account {
                    id: row.get(0)?,
                    email: row.get(1)?,
                    provider: row.get(2)?,
                    imap_host: row.get(3)?,
                    imap_port: row.get(4)?,
                    security: row.get(5)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    /// Every mailbox that holds at least one message, by name.
    pub fn mailboxes(&self) -> Result<Vec<MailboxCount>> {
        let mut stmt = self
            .conn
            .prepare_cached("SELECT mailbox, count(*) FROM messages GROUP BY mailbox ORDER BY mailbox")?;
        let rows = stmt
            .query_map([], |row| {
                Ok(MailboxCount {
                    name: row.get(0)?,
                    messages: row.get(1)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(rows)
    }

    pub fn message_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT count(*) FROM messages", [], |row| row.get(0))?)
    }
}

fn list_item(row: &rusqlite::Row<'_>) -> rusqlite::Result<ListItem> {
    Ok(ListItem {
        id: row.get(0)?,
        subject: row.get(1)?,
        from_name: row.get(2)?,
        from_addr: row.get(3)?,
        date: row.get(4)?,
        preview: row.get(5)?,
    })
}

/// Quotes every word so user input can never break FTS5 query syntax.
fn prefix_query(input: &str) -> Option<String> {
    let terms: Vec<String> = input
        .split_whitespace()
        .map(|word| format!("\"{}\"*", word.replace('"', "\"\"")))
        .collect();
    (!terms.is_empty()).then(|| terms.join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn message<'a>(uid: u32, subject: &'a str, date: i64) -> NewMessage<'a> {
        NewMessage {
            account_id: LOCAL_ACCOUNT,
            mailbox: "INBOX",
            uid,
            message_id: None,
            subject,
            from_name: Some("Sara"),
            from_addr: Some("sara@example.com"),
            date: Some(date),
            preview: "",
        }
    }

    fn store_with(count: u32) -> Store {
        let store = Store::open_in_memory().unwrap();
        for uid in 1..=count {
            let subject = format!("Invoice {uid}");
            store
                .upsert_message(&message(uid, &subject, i64::from(uid) * 60))
                .unwrap();
        }
        store
    }

    #[test]
    fn pages_walk_newest_first_without_gaps() {
        let store = store_with(5);
        let first = store.list_page("INBOX", None, 2).unwrap();
        let second = store.list_page("INBOX", first.next, 2).unwrap();
        let third = store.list_page("INBOX", second.next, 2).unwrap();

        let subjects: Vec<_> = [&first, &second, &third]
            .iter()
            .flat_map(|p| p.items.iter().map(|i| i.subject.clone()))
            .collect();
        assert_eq!(
            subjects,
            ["Invoice 5", "Invoice 4", "Invoice 3", "Invoice 2", "Invoice 1"]
        );
        assert_eq!(third.next, None);
    }

    #[test]
    fn same_uid_in_two_accounts_are_two_messages() {
        let store = store_with(1);
        let other = NewAccount {
            email: "me@example.com",
            provider: "other",
            imap_host: "imap.example.com",
            imap_port: 993,
            security: "tls",
        };
        let account = store.upsert_account(&other).unwrap();
        assert_eq!(
            store.upsert_account(&other).unwrap(),
            account,
            "same address, same id"
        );
        let mut m = message(1, "From the real account", 120);
        m.account_id = account;
        store.upsert_message(&m).unwrap();
        assert_eq!(store.message_count().unwrap(), 2);
        assert_eq!(store.accounts().unwrap().len(), 1);
    }

    #[test]
    fn version_one_databases_upgrade_in_place() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(schema::MIGRATIONS[0]).unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
        conn.execute(
            "INSERT INTO messages (mailbox, uid, subject, preview) VALUES ('INBOX', 7, 'Kept', 'body')",
            [],
        )
        .unwrap();
        let store = Store::init(conn).unwrap();
        let hits = store.search("kept", 10).unwrap();
        assert_eq!(hits.len(), 1, "old rows survive and stay searchable");
    }

    #[test]
    fn mailboxes_are_counted() {
        let store = store_with(3);
        let counts = store.mailboxes().unwrap();
        assert_eq!(
            counts,
            [MailboxCount {
                name: "INBOX".into(),
                messages: 3
            }]
        );
    }

    #[test]
    fn upsert_replaces_by_mailbox_and_uid() {
        let store = store_with(1);
        store
            .upsert_message(&message(1, "Invoice 1 (corrected)", 60))
            .unwrap();
        assert_eq!(store.message_count().unwrap(), 1);
    }

    #[test]
    fn search_matches_prefixes_and_survives_odd_input() {
        let store = store_with(3);
        let hits = store.search("invo 2", 10).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].subject, "Invoice 2");

        for odd in ["\"", "AND OR NOT", "*", "a\"b", "   "] {
            assert!(store.search(odd, 10).is_ok(), "query {odd:?} failed");
        }
    }
}
