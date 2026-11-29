//! Turns raw RFC 5322 messages into what the message list needs, and cleans
//! HTML bodies before the reader shows them.

use std::borrow::Cow;

use mail_parser::MessageParser;
/// Number of characters kept for the one-line preview in the message list.
pub const PREVIEW_CHARS: usize = 160;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub message_id: Option<String>,
    pub subject: String,
    pub from_name: Option<String>,
    pub from_addr: Option<String>,
    /// Seconds since the Unix epoch, taken from the Date header.
    pub date: Option<i64>,
    pub preview: String,
}

/// Parses a raw message. Returns `None` when the bytes are not a message at all;
/// missing or malformed headers come back as empty fields instead.
pub fn summarize(raw: &[u8]) -> Option<Summary> {
    let message = MessageParser::default().parse(raw)?;

    let sender = message.from().and_then(|list| list.first());
    let preview = message
        .body_text(0)
        .map(|text| preview_of(&text))
        .unwrap_or_default();

    Some(Summary {
        message_id: message.message_id().map(str::to_owned),
        subject: message.subject().unwrap_or_default().to_owned(),
        from_name: sender.and_then(|a| a.name()).map(str::to_owned),
        from_addr: sender.and_then(|a| a.address()).map(str::to_owned),
        date: message.date().map(|d| d.to_timestamp()),
        preview,
    })
}

/// Collapses runs of whitespace and cuts the text to [`PREVIEW_CHARS`].
pub fn preview_of(text: &str) -> String {
    let mut out = String::with_capacity(PREVIEW_CHARS);
    let mut count = 0;
    for word in text.split_whitespace() {
        if count > 0 {
            if count == PREVIEW_CHARS {
                break;
            }
            out.push(' ');
            count += 1;
        }
        for ch in word.chars() {
            if count == PREVIEW_CHARS {
                return out;
            }
            out.push(ch);
            count += 1;
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteContent {
    Block,
    Allow,
}

/// Removes scripts, event handlers and other active content. With
/// [`RemoteContent::Block`], images that would load from the network are
/// dropped so opening a mail never tells the sender it was read.
pub fn sanitize_html(html: &str, remote: RemoteContent) -> String {
    let mut builder = ammonia::Builder::default();
    builder.add_url_schemes(["cid", "data"]);
    if remote == RemoteContent::Block {
        builder.attribute_filter(|element, attribute, value| {
            let loads_remote = element == "img" && matches!(attribute, "src" | "srcset") && is_remote(value);
            if loads_remote {
                None
            } else {
                Some(Cow::Borrowed(value))
            }
        });
    }
    builder.clean(html).to_string()
}

fn is_remote(url: &str) -> bool {
    let url = url.trim_start().as_bytes();
    let starts_with = |prefix: &[u8]| {
        url.get(..prefix.len())
            .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
    };
    starts_with(b"http:") || starts_with(b"https:") || starts_with(b"//")
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIMPLE: &[u8] = b"From: Sara Ahmadi <sara@example.com>\r\n\
To: you@example.com\r\n\
Subject: Lunch on Friday?\r\n\
Message-ID: <abc123@example.com>\r\n\
Date: Mon, 30 Nov 2026 09:15:00 +0000\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
Are you free   on Friday?\r\n\r\nThe new place opens at noon.\r\n";

    #[test]
    fn summarizes_a_plain_message() {
        let summary = summarize(SIMPLE);
        assert_eq!(
            summary,
            Some(Summary {
                message_id: Some("abc123@example.com".into()),
                subject: "Lunch on Friday?".into(),
                from_name: Some("Sara Ahmadi".into()),
                from_addr: Some("sara@example.com".into()),
                date: Some(1_796_030_100),
                preview: "Are you free on Friday? The new place opens at noon.".into(),
            })
        );
    }

    #[test]
    fn missing_headers_become_empty_fields() {
        let summary = summarize(b"\r\nbody only\r\n");
        let summary = summary.as_ref();
        assert_eq!(summary.map(|s| s.subject.as_str()), Some(""));
        assert_eq!(summary.and_then(|s| s.from_addr.as_deref()), None);
    }

    #[test]
    fn preview_is_capped_and_counts_characters_not_bytes() {
        let persian = "سلام ".repeat(100);
        let preview = preview_of(&persian);
        assert_eq!(preview.chars().count(), PREVIEW_CHARS);
    }

    #[test]
    fn sanitizer_strips_scripts_and_handlers() {
        let html = r#"<p onclick="steal()">Hi</p><script>alert(1)</script>"#;
        assert_eq!(sanitize_html(html, RemoteContent::Allow), "<p>Hi</p>");
    }

    #[test]
    fn sanitizer_blocks_remote_images_by_choice() {
        let html = r#"<img src="https://tracker.example/p.gif"><img src="cid:logo">"#;
        assert_eq!(
            sanitize_html(html, RemoteContent::Block),
            r#"<img><img src="cid:logo">"#
        );
        assert_eq!(
            sanitize_html(html, RemoteContent::Allow),
            r#"<img src="https://tracker.example/p.gif"><img src="cid:logo">"#
        );
    }
}
