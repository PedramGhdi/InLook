//! Mail providers the sign-in screen offers, with their IMAP servers.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Security {
    /// TLS from the first byte (port 993).
    Tls,
    /// No encryption. Allowed only for servers on this machine, such as a
    /// local bridge or a test server.
    PlainLocal,
}

impl Security {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tls => "tls",
            Self::PlainLocal => "plain-local",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    pub domains: &'static str,
    pub imap_host: &'static str,
    pub imap_port: u16,
    /// Where the user creates an app password for this provider.
    pub app_password_url: Option<&'static str>,
    /// Why the provider can't be used yet, when it can't.
    pub unavailable: Option<&'static str>,
}

pub const OTHER: &str = "other";

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "gmail",
        name: "Gmail",
        domains: "gmail.com, googlemail.com",
        imap_host: "imap.gmail.com",
        imap_port: 993,
        app_password_url: Some("https://myaccount.google.com/apppasswords"),
        unavailable: None,
    },
    Provider {
        id: "yahoo",
        name: "Yahoo Mail",
        domains: "yahoo.com, ymail.com",
        imap_host: "imap.mail.yahoo.com",
        imap_port: 993,
        app_password_url: Some("https://login.yahoo.com/account/security/app-passwords"),
        unavailable: None,
    },
    Provider {
        id: "icloud",
        name: "iCloud Mail",
        domains: "icloud.com, me.com, mac.com",
        imap_host: "imap.mail.me.com",
        imap_port: 993,
        app_password_url: Some("https://account.apple.com/account/manage"),
        unavailable: None,
    },
    Provider {
        id: "fastmail",
        name: "Fastmail",
        domains: "fastmail.com",
        imap_host: "imap.fastmail.com",
        imap_port: 993,
        app_password_url: Some("https://app.fastmail.com/settings/security/apps"),
        unavailable: None,
    },
    Provider {
        id: "outlook",
        name: "Outlook.com",
        domains: "outlook.com, hotmail.com, live.com",
        imap_host: "outlook.office365.com",
        imap_port: 993,
        app_password_url: None,
        unavailable: Some("Microsoft only allows its own sign-in page here. That's coming next."),
    },
];

pub fn find(id: &str) -> Option<&'static Provider> {
    PROVIDERS.iter().find(|p| p.id == id)
}

/// True for names that can only reach this machine.
pub fn is_local_host(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1" | "[::1]")
}
