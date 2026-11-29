//! The engine owns the local store and everything that feeds it. The desktop
//! host calls into it from worker threads; it never runs on the UI thread.

use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use inlook_store::{
    Account, Cursor, LOCAL_ACCOUNT, ListItem, MailboxCount, NewAccount, NewMessage, Page, Store, StoreError,
};

pub mod imap;
pub mod providers;
pub mod secrets;

use imap::{ImapError, Server};
use providers::Security;
use secrets::{SecretError, Secrets};

/// How many of the newest inbox messages a new account brings in at sign-in.
pub const FIRST_FETCH: u32 = 200;

pub use inlook_mime::{RemoteContent, Summary};
pub use inlook_store as store;

#[derive(Debug, thiserror::Error)]
pub enum EngineError {
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error("not a mail message")]
    NotAMessage,
    #[error("the store lock was poisoned by an earlier panic")]
    Poisoned,
    #[error(transparent)]
    Imap(#[from] ImapError),
    #[error(transparent)]
    Secret(#[from] SecretError),
    #[error("unknown mail provider \"{0}\"")]
    UnknownProvider(String),
    #[error("{0}")]
    Unavailable(&'static str),
    #[error("enter a full email address, like name@example.com")]
    InvalidAddress,
    #[error("enter the app password")]
    MissingPassword,
}

/// What the sign-in screen sends.
#[derive(Debug, Clone)]
pub struct SignIn {
    pub provider: String,
    pub email: String,
    pub password: String,
    /// Only for the "other" provider.
    pub server: Option<Server>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub account: Account,
    pub imported: usize,
}

pub type Result<T> = std::result::Result<T, EngineError>;

pub struct Engine {
    store: Mutex<Store>,
    secrets: Box<dyn Secrets>,
}

impl Engine {
    /// Opens the store at `db_path` and keeps passwords in the system keychain.
    pub fn open(db_path: &Path) -> Result<Self> {
        Self::open_with(db_path, Box::new(secrets::Keychain))
    }

    pub fn open_with(db_path: &Path, secrets: Box<dyn Secrets>) -> Result<Self> {
        Ok(Self {
            store: Mutex::new(Store::open(db_path)?),
            secrets,
        })
    }

    pub fn open_in_memory() -> Result<Self> {
        Ok(Self {
            store: Mutex::new(Store::open_in_memory()?),
            secrets: Box::new(secrets::InMemory::default()),
        })
    }

    fn store(&self) -> Result<MutexGuard<'_, Store>> {
        self.store.lock().map_err(|_| EngineError::Poisoned)
    }

    /// Parses a raw message and saves it under `mailbox`/`uid`. Returns the row id.
    pub fn import_raw(&self, mailbox: &str, uid: u32, raw: &[u8]) -> Result<i64> {
        self.import_for(LOCAL_ACCOUNT, mailbox, uid, raw)
    }

    fn import_for(&self, account_id: i64, mailbox: &str, uid: u32, raw: &[u8]) -> Result<i64> {
        let summary = inlook_mime::summarize(raw).ok_or(EngineError::NotAMessage)?;
        let row = NewMessage {
            account_id,
            mailbox,
            uid,
            message_id: summary.message_id.as_deref(),
            subject: &summary.subject,
            from_name: summary.from_name.as_deref(),
            from_addr: summary.from_addr.as_deref(),
            date: summary.date,
            preview: &summary.preview,
        };
        Ok(self.store()?.upsert_message(&row)?)
    }

    pub fn list(&self, mailbox: &str, after: Option<Cursor>, limit: u32) -> Result<Page> {
        Ok(self.store()?.list_page(mailbox, after, limit)?)
    }

    pub fn mailboxes(&self) -> Result<Vec<MailboxCount>> {
        Ok(self.store()?.mailboxes()?)
    }

    pub fn accounts(&self) -> Result<Vec<Account>> {
        Ok(self.store()?.accounts()?)
    }

    /// Signs in to the account, brings in its newest inbox messages, then
    /// saves the account and keeps the password in the keychain. Nothing is
    /// saved unless the server accepted the sign-in.
    pub async fn add_account(&self, request: SignIn) -> Result<Added> {
        let email = request.email.trim().to_owned();
        if !looks_like_address(&email) {
            return Err(EngineError::InvalidAddress);
        }
        if request.password.is_empty() {
            return Err(EngineError::MissingPassword);
        }
        let (provider_id, server) = resolve(&request)?;

        let fetched =
            imap::sign_in_and_fetch(&server, &email, &request.password, "INBOX", FIRST_FETCH).await?;

        self.secrets.set(&email, &request.password)?;
        let id = self.store()?.upsert_account(&NewAccount {
            email: &email,
            provider: &provider_id,
            imap_host: &server.host,
            imap_port: server.port,
            security: server.security.as_str(),
        })?;
        let mut imported = 0;
        for message in &fetched {
            // A message the parser rejects is skipped, not fatal to the sign-in.
            if self.import_for(id, "INBOX", message.uid, &message.raw).is_ok() {
                imported += 1;
            }
        }
        let account = Account {
            id,
            email,
            provider: provider_id,
            imap_host: server.host,
            imap_port: server.port,
            security: server.security.as_str().to_owned(),
        };
        Ok(Added { account, imported })
    }

    pub fn search(&self, query: &str, limit: u32) -> Result<Vec<ListItem>> {
        Ok(self.store()?.search(query, limit)?)
    }
}

fn looks_like_address(email: &str) -> bool {
    match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty()
                && domain.contains('.')
                && !domain.starts_with('.')
                && !email.contains(char::is_whitespace)
        }
        None => false,
    }
}

fn resolve(request: &SignIn) -> Result<(String, Server)> {
    if request.provider == providers::OTHER {
        let server = request
            .server
            .clone()
            .ok_or(EngineError::UnknownProvider(request.provider.clone()))?;
        return Ok((providers::OTHER.to_owned(), server));
    }
    let provider = providers::find(&request.provider)
        .ok_or_else(|| EngineError::UnknownProvider(request.provider.clone()))?;
    if let Some(reason) = provider.unavailable {
        return Err(EngineError::Unavailable(reason));
    }
    Ok((
        provider.id.to_owned(),
        Server {
            host: provider.imap_host.to_owned(),
            port: provider.imap_port,
            security: Security::Tls,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_mail_shows_up_in_list_and_search() {
        let engine = Engine::open_in_memory().unwrap();
        let raw = b"From: Reza <reza@example.com>\r\nSubject: Flight tickets\r\n\
Date: Tue, 01 Dec 2026 08:00:00 +0000\r\n\r\nBoarding passes attached.\r\n";
        engine.import_raw("INBOX", 42, raw).unwrap();

        let page = engine.list("INBOX", None, 50).unwrap();
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].subject, "Flight tickets");
        assert_eq!(engine.search("boarding", 10).unwrap().len(), 1);
    }

    fn sign_in(provider: &str, email: &str, server: Option<Server>) -> SignIn {
        SignIn {
            provider: provider.into(),
            email: email.into(),
            password: "app-password".into(),
            server,
        }
    }

    #[tokio::test]
    async fn sign_in_checks_input_before_touching_the_network() {
        let engine = Engine::open_in_memory().unwrap();
        let bad = engine.add_account(sign_in("gmail", "not-an-address", None)).await;
        assert!(matches!(bad, Err(EngineError::InvalidAddress)));
        let outlook = engine
            .add_account(sign_in("outlook", "me@outlook.com", None))
            .await;
        assert!(matches!(outlook, Err(EngineError::Unavailable(_))));
        let remote_plain = Server {
            host: "mail.example.com".into(),
            port: 143,
            security: Security::PlainLocal,
        };
        let plain = engine
            .add_account(sign_in("other", "me@example.com", Some(remote_plain)))
            .await;
        assert!(matches!(plain, Err(EngineError::Imap(ImapError::PlainRemote(_)))));
        assert!(
            engine.accounts().unwrap().is_empty(),
            "nothing saved after a failed sign-in"
        );
    }

    #[tokio::test]
    async fn unreachable_server_is_a_clear_error() {
        let engine = Engine::open_in_memory().unwrap();
        let closed = Server {
            host: "127.0.0.1".into(),
            port: 1,
            security: Security::PlainLocal,
        };
        let result = engine
            .add_account(sign_in("other", "me@example.com", Some(closed)))
            .await;
        assert!(
            matches!(result, Err(EngineError::Imap(ImapError::Connect { .. }))),
            "{result:?}"
        );
    }

    #[test]
    fn rejects_bytes_that_are_not_mail() {
        let engine = Engine::open_in_memory().unwrap();
        assert!(matches!(
            engine.import_raw("INBOX", 1, b""),
            Err(EngineError::NotAMessage)
        ));
    }
}
