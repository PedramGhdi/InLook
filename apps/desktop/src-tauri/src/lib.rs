use std::path::PathBuf;
use std::sync::Arc;

use inlook_engine::imap::Server;
use inlook_engine::providers::{self, Security};
use inlook_engine::store::{Account, Cursor, ListItem, MailboxCount, Page};
use inlook_engine::{Engine, SignIn, secrets};
use serde::{Deserialize, Serialize};
use specta_typescript::Number;
use tauri::{Manager, State};

/// The largest page the UI may ask for in one call.
const MAX_PAGE: u32 = 500;

#[derive(Debug, Serialize, specta::Type, thiserror::Error)]
#[error("{message}")]
pub struct CommandError {
    message: String,
}

impl CommandError {
    fn new(err: impl std::fmt::Display) -> Self {
        Self {
            message: err.to_string(),
        }
    }
}

type CommandResult<T> = Result<T, CommandError>;

#[derive(Debug, Serialize, specta::Type)]
pub struct AppInfo {
    version: String,
    data_dir: String,
}

/// One row of the message list as the UI sees it. Row ids and Unix
/// timestamps stay far below 2^53, so exporting them as JS numbers is exact.
#[derive(Debug, Serialize, specta::Type)]
pub struct MessageRow {
    #[specta(type = Number)]
    id: i64,
    subject: String,
    from_name: Option<String>,
    from_addr: Option<String>,
    #[specta(type = Option<Number>)]
    date: Option<i64>,
    preview: String,
}

impl From<ListItem> for MessageRow {
    fn from(item: ListItem) -> Self {
        Self {
            id: item.id,
            subject: item.subject,
            from_name: item.from_name,
            from_addr: item.from_addr,
            date: item.date,
            preview: item.preview,
        }
    }
}

#[derive(Debug, Serialize, specta::Type)]
pub struct Mailbox {
    name: String,
    #[specta(type = Number)]
    messages: i64,
}

impl From<MailboxCount> for Mailbox {
    fn from(m: MailboxCount) -> Self {
        Self {
            name: m.name,
            messages: m.messages,
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, specta::Type)]
pub struct PageCursor {
    #[specta(type = Number)]
    date: i64,
    #[specta(type = Number)]
    id: i64,
}

#[derive(Debug, Serialize, specta::Type)]
pub struct MessagePage {
    items: Vec<MessageRow>,
    next: Option<PageCursor>,
}

impl From<Page> for MessagePage {
    fn from(page: Page) -> Self {
        Self {
            items: page.items.into_iter().map(MessageRow::from).collect(),
            next: page.next.map(|c| PageCursor {
                date: c.date,
                id: c.id,
            }),
        }
    }
}

#[derive(Debug, Serialize, specta::Type)]
pub struct ProviderView {
    id: String,
    name: String,
    domains: String,
    app_password_url: Option<String>,
    unavailable: Option<String>,
}

#[derive(Debug, Serialize, specta::Type)]
pub struct AccountView {
    #[specta(type = Number)]
    id: i64,
    email: String,
    provider: String,
}

impl From<Account> for AccountView {
    fn from(a: Account) -> Self {
        Self {
            id: a.id,
            email: a.email,
            provider: a.provider,
        }
    }
}

/// The server for the "other" provider, typed by the user.
#[derive(Debug, Deserialize, specta::Type)]
pub struct CustomServer {
    host: String,
    port: u16,
    /// Unencrypted, for a server on this computer only.
    plain_local: bool,
}

#[derive(Debug, Serialize, specta::Type)]
pub struct SignInResult {
    account: AccountView,
    imported: u32,
}

struct AppState {
    /// The engine, or why it couldn't start. The window opens either way, so a
    /// broken store shows a message instead of killing the app at launch.
    engine: Result<Arc<Engine>, String>,
    data_dir: PathBuf,
}

impl AppState {
    fn engine(&self) -> CommandResult<Arc<Engine>> {
        self.engine
            .as_ref()
            .map(Arc::clone)
            .map_err(|reason| CommandError {
                message: reason.clone(),
            })
    }
}

/// Opens the mail store in `dir`. Every failure becomes a message for the window.
fn open_engine(dir: &std::path::Path, secrets: Box<dyn secrets::Secrets>) -> Result<Arc<Engine>, String> {
    std::fs::create_dir_all(dir)
        .map_err(|e| format!("InLook couldn’t create its data folder at {}: {e}", dir.display()))?;
    let db = dir.join("inlook.sqlite3");
    Engine::open_with(&db, secrets)
        .map(Arc::new)
        .map_err(|e| format!("InLook couldn’t open its mail store at {}: {e}", db.display()))
}

/// Runs engine work on the blocking pool so the main thread never touches disk.
async fn with_engine<T, F>(state: &AppState, work: F) -> CommandResult<T>
where
    T: Send + 'static,
    F: FnOnce(&Engine) -> inlook_engine::Result<T> + Send + 'static,
{
    let engine = state.engine()?;
    tauri::async_runtime::spawn_blocking(move || work(&engine))
        .await
        .map_err(CommandError::new)?
        .map_err(CommandError::new)
}

#[tauri::command]
#[specta::specta]
async fn app_info(state: State<'_, AppState>) -> CommandResult<AppInfo> {
    Ok(AppInfo {
        version: env!("CARGO_PKG_VERSION").to_owned(),
        data_dir: state.data_dir.display().to_string(),
    })
}

#[tauri::command]
#[specta::specta]
async fn list_mailboxes(state: State<'_, AppState>) -> CommandResult<Vec<Mailbox>> {
    let boxes = with_engine(&state, |engine| engine.mailboxes()).await?;
    Ok(boxes.into_iter().map(Mailbox::from).collect())
}

#[tauri::command]
#[specta::specta]
async fn list_messages(
    state: State<'_, AppState>,
    mailbox: String,
    after: Option<PageCursor>,
    limit: u32,
) -> CommandResult<MessagePage> {
    let limit = limit.clamp(1, MAX_PAGE);
    let after = after.map(|c| Cursor {
        date: c.date,
        id: c.id,
    });
    let page = with_engine(&state, move |engine| engine.list(&mailbox, after, limit)).await?;
    Ok(page.into())
}

#[tauri::command]
#[specta::specta]
async fn search_messages(
    state: State<'_, AppState>,
    query: String,
    limit: u32,
) -> CommandResult<Vec<MessageRow>> {
    let limit = limit.clamp(1, MAX_PAGE);
    let hits = with_engine(&state, move |engine| engine.search(&query, limit)).await?;
    Ok(hits.into_iter().map(MessageRow::from).collect())
}

#[tauri::command]
#[specta::specta]
fn list_providers() -> Vec<ProviderView> {
    providers::PROVIDERS
        .iter()
        .map(|p| ProviderView {
            id: p.id.to_owned(),
            name: p.name.to_owned(),
            domains: p.domains.to_owned(),
            app_password_url: p.app_password_url.map(str::to_owned),
            unavailable: p.unavailable.map(str::to_owned),
        })
        .collect()
}

#[tauri::command]
#[specta::specta]
async fn list_accounts(state: State<'_, AppState>) -> CommandResult<Vec<AccountView>> {
    let accounts = with_engine(&state, |engine| engine.accounts()).await?;
    Ok(accounts.into_iter().map(AccountView::from).collect())
}

/// Signs in over IMAP and brings in the newest inbox messages. Runs on the
/// async runtime, so the network wait never blocks the window.
#[tauri::command]
#[specta::specta]
async fn add_account(
    state: State<'_, AppState>,
    provider: String,
    email: String,
    password: String,
    server: Option<CustomServer>,
) -> CommandResult<SignInResult> {
    let server = server.map(|s| Server {
        host: s.host.trim().to_owned(),
        port: s.port,
        security: if s.plain_local {
            Security::PlainLocal
        } else {
            Security::Tls
        },
    });
    let engine = state.engine()?;
    let added = engine
        .add_account(SignIn {
            provider,
            email,
            password,
            server,
        })
        .await
        .map_err(CommandError::new)?;
    Ok(SignInResult {
        account: added.account.into(),
        imported: u32::try_from(added.imported).unwrap_or(u32::MAX),
    })
}

fn bindings() -> tauri_specta::Builder<tauri::Wry> {
    tauri_specta::Builder::<tauri::Wry>::new().commands(tauri_specta::collect_commands![
        app_info,
        list_providers,
        list_accounts,
        add_account,
        list_mailboxes,
        list_messages,
        search_messages
    ])
}

/// `INLOOK_DATA_DIR` overrides the platform data folder. Tests and the
/// benchmark harness use it to point the app at a prepared mailbox.
fn data_dir(app: &tauri::App) -> tauri::Result<PathBuf> {
    match std::env::var_os("INLOOK_DATA_DIR") {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => app.path().app_data_dir(),
    }
}

#[cfg(feature = "e2e")]
mod e2e {
    use std::sync::OnceLock;

    use tauri::{Listener, Webview, webview::PageLoadPayload};

    static SCRIPT: OnceLock<String> = OnceLock::new();

    /// Loads the suite and exits the app with its result once it reports.
    /// A missing or unreadable script is reported and skipped; it never stops the app.
    pub fn install(app: &tauri::App) {
        let Some(path) = std::env::var_os("INLOOK_E2E_SCRIPT").filter(|p| !p.is_empty()) else {
            return;
        };
        let script = match std::fs::read_to_string(&path) {
            Ok(script) => script,
            Err(err) => {
                eprintln!("e2e: can't read {}: {err}", std::path::Path::new(&path).display());
                return;
            }
        };
        let _ = SCRIPT.set(script);
        let handle = app.handle().clone();
        let report = std::env::var_os("INLOOK_E2E_REPORT");
        app.listen_any("e2e:done", move |event| {
            println!("{}", event.payload());
            // Windows GUI builds have no console, so the report can also go to a file.
            if let Some(path) = &report
                && let Err(err) = std::fs::write(path, event.payload())
            {
                eprintln!("e2e: could not write the report: {err}");
            }
            let passed = event.payload().contains("\"failed\":0");
            handle.exit(if passed { 0 } else { 1 });
        });
    }

    pub fn on_page_load(webview: &Webview, payload: &PageLoadPayload<'_>) {
        if payload.event() == tauri::webview::PageLoadEvent::Finished
            && let Some(script) = SCRIPT.get()
            && let Err(err) = webview.eval(script)
        {
            eprintln!("e2e: could not start the suite: {err}");
        }
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = bindings();
    let app = tauri::Builder::default();
    #[cfg(feature = "e2e")]
    let app = app.on_page_load(e2e::on_page_load);
    let result = app
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(builder.invoke_handler())
        // Setup must not fail: on macOS an error here aborts inside the launch
        // event before any window exists. Problems are kept and shown instead.
        .setup(move |app| {
            builder.mount_events(app);
            #[cfg(feature = "e2e")]
            e2e::install(app);
            // Tests and benchmarks keep passwords in memory, out of the real keychain.
            let secrets: Box<dyn secrets::Secrets> = match std::env::var("INLOOK_SECRET_STORE").as_deref() {
                Ok("memory") => Box::new(secrets::InMemory::default()),
                _ => Box::new(secrets::Keychain),
            };
            let (engine, dir) = match data_dir(app) {
                Ok(dir) => (open_engine(&dir, secrets), dir),
                Err(e) => (
                    Err(format!("InLook couldn’t find a data folder: {e}")),
                    PathBuf::new(),
                ),
            };
            if let Err(reason) = &engine {
                eprintln!("{reason}");
            }
            app.manage(AppState {
                engine,
                data_dir: dir,
            });
            Ok(())
        })
        .run(tauri::generate_context!());

    if let Err(err) = result {
        eprintln!("InLook failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_store_that_cannot_open_is_a_message_not_a_crash() {
        // A regular file where the data folder should be.
        let file = std::env::temp_dir().join(format!("inlook-not-a-dir-{}", std::process::id()));
        std::fs::write(&file, b"x").expect("write marker file");
        let result = open_engine(&file.join("data"), Box::new(secrets::InMemory::default()));
        let _ = std::fs::remove_file(&file);
        let message = result.err().expect("opening under a file must fail");
        assert!(
            message.starts_with("InLook couldn’t create its data folder"),
            "{message}"
        );
    }

    /// Regenerates `src/bindings.ts`. Run `cargo test -p inlook-desktop` after changing a command.
    #[test]
    fn export_bindings() {
        let ts = specta_typescript::Typescript::default();
        bindings()
            .export(ts, concat!(env!("CARGO_MANIFEST_DIR"), "/../src/bindings.ts"))
            .expect("export TypeScript bindings");
    }
}
