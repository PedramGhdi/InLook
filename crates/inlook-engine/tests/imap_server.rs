//! Signs in to a real IMAP server and checks the newest mail comes in.
//! Needs a server on this machine, so it runs only when INLOOK_TEST_IMAP is set:
//!
//! docker run -d -p 127.0.0.1:3143:3143 \
//!   -e GREENMAIL_OPTS="-Dgreenmail.setup.test.all -Dgreenmail.hostname=0.0.0.0 -Dgreenmail.auth.disabled" \
//!   greenmail/standalone:2.1.3
//! INLOOK_TEST_IMAP=127.0.0.1:3143 cargo test -p inlook-engine --test imap_server

use inlook_engine::imap::Server;
use inlook_engine::providers::Security;
use inlook_engine::{Engine, SignIn};
use tokio::net::TcpStream;

fn server() -> Option<Server> {
    let addr = std::env::var("INLOOK_TEST_IMAP").ok()?;
    let (host, port) = addr.rsplit_once(':')?;
    Some(Server {
        host: host.to_owned(),
        port: port.parse().ok()?,
        security: Security::PlainLocal,
    })
}

type TestResult = Result<(), Box<dyn std::error::Error>>;

async fn seed(server: &Server, user: &str, count: usize) -> TestResult {
    let tcp = TcpStream::connect((server.host.as_str(), server.port)).await?;
    let mut client = async_imap::Client::new(tcp);
    client
        .read_response()
        .await?
        .ok_or("no greeting from the server")?;
    let mut session = client.login(user, "seed").await.map_err(|(e, _)| e)?;
    for n in 0..count {
        let raw = format!(
            "From: Sara <sara@example.com>\r\nTo: {user}\r\nSubject: Seeded {n}\r\n\
             Date: Mon, 30 Nov 2026 10:{n:02}:00 +0000\r\nMessage-ID: <{n}.{user}>\r\n\r\nBody {n}\r\n"
        );
        session.append("INBOX", None, None, raw.as_bytes()).await?;
    }
    session.logout().await?;
    Ok(())
}

#[tokio::test]
async fn signs_in_and_brings_in_the_inbox() -> TestResult {
    let Some(server) = server() else {
        eprintln!("INLOOK_TEST_IMAP not set; skipping");
        return Ok(());
    };
    let user = format!("t{}@example.com", std::process::id());
    seed(&server, &user, 5).await?;

    let engine = Engine::open_in_memory()?;
    let added = engine
        .add_account(SignIn {
            provider: "other".into(),
            email: user.clone(),
            password: "app-password".into(),
            server: Some(server),
        })
        .await?;

    assert_eq!(added.imported, 5);
    assert_eq!(added.account.email, user);
    let page = engine.list("INBOX", None, 50)?;
    assert_eq!(page.items.first().map(|m| m.subject.as_str()), Some("Seeded 4"));
    assert_eq!(engine.search("seeded", 50)?.len(), 5);
    Ok(())
}
