use rusqlite::Connection;

use crate::{Result, StoreError};

/// Each entry moves the schema up one version. Append only; never edit a
/// migration that has shipped.
pub(crate) const MIGRATIONS: &[&str] = &[
    // 1: messages and their full-text index
    "CREATE TABLE messages (
        id         INTEGER PRIMARY KEY,
        mailbox    TEXT    NOT NULL,
        uid        INTEGER NOT NULL,
        message_id TEXT,
        subject    TEXT    NOT NULL DEFAULT '',
        from_name  TEXT,
        from_addr  TEXT,
        date       INTEGER,
        preview    TEXT    NOT NULL DEFAULT '',
        UNIQUE (mailbox, uid)
    );
    CREATE INDEX messages_by_date ON messages (mailbox, coalesce(date, 0) DESC, id DESC);

    CREATE VIRTUAL TABLE messages_fts USING fts5 (
        subject, from_name, from_addr, preview,
        content = 'messages', content_rowid = 'id',
        tokenize = 'unicode61 remove_diacritics 2'
    );
    CREATE TRIGGER messages_ai AFTER INSERT ON messages BEGIN
        INSERT INTO messages_fts (rowid, subject, from_name, from_addr, preview)
        VALUES (new.id, new.subject, new.from_name, new.from_addr, new.preview);
    END;
    CREATE TRIGGER messages_ad AFTER DELETE ON messages BEGIN
        INSERT INTO messages_fts (messages_fts, rowid, subject, from_name, from_addr, preview)
        VALUES ('delete', old.id, old.subject, old.from_name, old.from_addr, old.preview);
    END;
    CREATE TRIGGER messages_au AFTER UPDATE ON messages BEGIN
        INSERT INTO messages_fts (messages_fts, rowid, subject, from_name, from_addr, preview)
        VALUES ('delete', old.id, old.subject, old.from_name, old.from_addr, old.preview);
        INSERT INTO messages_fts (rowid, subject, from_name, from_addr, preview)
        VALUES (new.id, new.subject, new.from_name, new.from_addr, new.preview);
    END;",
    // 2: accounts, and messages keyed by account so two accounts can share a UID
    "CREATE TABLE accounts (
        id        INTEGER PRIMARY KEY,
        email     TEXT    NOT NULL UNIQUE,
        provider  TEXT    NOT NULL,
        imap_host TEXT    NOT NULL,
        imap_port INTEGER NOT NULL,
        security  TEXT    NOT NULL,
        added_at  INTEGER NOT NULL DEFAULT (unixepoch())
    );

    DROP TRIGGER messages_ai;
    DROP TRIGGER messages_ad;
    DROP TRIGGER messages_au;
    DROP INDEX messages_by_date;
    ALTER TABLE messages RENAME TO messages_v1;

    CREATE TABLE messages (
        id         INTEGER PRIMARY KEY,
        account_id INTEGER NOT NULL DEFAULT 0,
        mailbox    TEXT    NOT NULL,
        uid        INTEGER NOT NULL,
        message_id TEXT,
        subject    TEXT    NOT NULL DEFAULT '',
        from_name  TEXT,
        from_addr  TEXT,
        date       INTEGER,
        preview    TEXT    NOT NULL DEFAULT '',
        UNIQUE (account_id, mailbox, uid)
    );
    INSERT INTO messages (id, mailbox, uid, message_id, subject, from_name, from_addr, date, preview)
        SELECT id, mailbox, uid, message_id, subject, from_name, from_addr, date, preview FROM messages_v1;
    DROP TABLE messages_v1;
    CREATE INDEX messages_by_date ON messages (mailbox, coalesce(date, 0) DESC, id DESC);

    CREATE TRIGGER messages_ai AFTER INSERT ON messages BEGIN
        INSERT INTO messages_fts (rowid, subject, from_name, from_addr, preview)
        VALUES (new.id, new.subject, new.from_name, new.from_addr, new.preview);
    END;
    CREATE TRIGGER messages_ad AFTER DELETE ON messages BEGIN
        INSERT INTO messages_fts (messages_fts, rowid, subject, from_name, from_addr, preview)
        VALUES ('delete', old.id, old.subject, old.from_name, old.from_addr, old.preview);
    END;
    CREATE TRIGGER messages_au AFTER UPDATE ON messages BEGIN
        INSERT INTO messages_fts (messages_fts, rowid, subject, from_name, from_addr, preview)
        VALUES ('delete', old.id, old.subject, old.from_name, old.from_addr, old.preview);
        INSERT INTO messages_fts (rowid, subject, from_name, from_addr, preview)
        VALUES (new.id, new.subject, new.from_name, new.from_addr, new.preview);
    END;",
];

pub(crate) fn migrate(conn: &Connection) -> Result<()> {
    let supported = MIGRATIONS.len() as i64;
    let current: i64 = conn.pragma_query_value(None, "user_version", |row| row.get(0))?;
    if current > supported {
        return Err(StoreError::SchemaTooNew {
            found: current,
            supported,
        });
    }
    for (index, sql) in MIGRATIONS.iter().enumerate().skip(current as usize) {
        let tx = conn.unchecked_transaction()?;
        tx.execute_batch(sql)?;
        tx.pragma_update(None, "user_version", index as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}
