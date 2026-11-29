//! A deterministic synthetic mailbox. The same seed always gives the same
//! messages, so benchmark runs on different machines see identical input.

use std::fmt::Write as _;

/// Small, fast and reproducible. Not for anything that needs real randomness.
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        // xorshift64*
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

const PEOPLE: &[(&str, &str)] = &[
    ("Sara Ahmadi", "sara@example.com"),
    ("Daniel Okafor", "daniel@example.org"),
    ("Mina Tehrani", "mina@example.net"),
    ("Lukas Weber", "lukas@example.de"),
    ("Priya Nair", "priya@example.in"),
    ("Tom Harris", "tom@example.co.uk"),
    ("Yuki Sato", "yuki@example.jp"),
    ("Billing", "billing@example.com"),
    ("رضا کریمی", "reza@example.ir"),
    ("نگار صالحی", "negar@example.ir"),
];

const SUBJECTS: &[&str] = &[
    "Invoice for November",
    "Lunch on Friday?",
    "Flight tickets and boarding passes",
    "Quarterly report draft",
    "Your order has shipped",
    "Re: contract changes",
    "Team offsite agenda",
    "Password reset requested",
    "Notes from today's call",
    "Weekend plans",
    "جلسه هفته آینده",
    "فاکتور ماه آبان",
];

const WORDS: &[&str] = &[
    "please", "review", "attached", "schedule", "update", "budget", "meeting", "tomorrow", "thanks",
    "project", "deadline", "numbers", "client", "design", "release", "travel", "hotel", "agenda", "question",
    "follow", "draft", "approve", "payment", "receipt",
];

const PERSIAN_WORDS: &[&str] = &[
    "سلام",
    "لطفا",
    "جلسه",
    "فردا",
    "گزارش",
    "پیوست",
    "ممنون",
    "پروژه",
    "پرداخت",
    "برنامه",
];

/// Builds message number `n` of the corpus as raw RFC 5322 bytes.
pub fn message(seed: u64, n: u64) -> Vec<u8> {
    let mut rng = Rng::new(seed ^ n.wrapping_mul(0xA24B_AED4_963E_E407));
    let (name, addr) = *rng.pick(PEOPLE);
    let subject = *rng.pick(SUBJECTS);
    let persian = addr.ends_with(".ir") || rng.below(10) == 0;
    let vocabulary = if persian { PERSIAN_WORDS } else { WORDS };

    // One message per ~5 minutes going back from 2026-12-01, newest last.
    let date = 1_796_083_200_i64 - (n as i64) * 300;
    let paragraphs = 1 + rng.below(4);

    let mut body = String::new();
    for _ in 0..paragraphs {
        let words = 20 + rng.below(60);
        for i in 0..words {
            if i > 0 {
                body.push(' ');
            }
            body.push_str(rng.pick(vocabulary));
        }
        body.push_str(".\r\n\r\n");
    }

    let mut raw = String::with_capacity(body.len() + 400);
    let _ = write!(
        raw,
        "From: =?utf-8?B?{}?= <{addr}>\r\n\
         To: you@example.com\r\n\
         Subject: =?utf-8?B?{}?=\r\n\
         Message-ID: <{n}.{seed}@corpus.inlook>\r\n\
         Date: {}\r\n\
         MIME-Version: 1.0\r\n\
         Content-Type: text/plain; charset=utf-8\r\n\
         Content-Transfer-Encoding: 8bit\r\n\r\n{body}",
        base64(name.as_bytes()),
        base64(format!("{subject} #{n}").as_bytes()),
        rfc2822(date),
    );
    raw.into_bytes()
}

fn base64(input: &[u8]) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let v = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(char::from(TABLE[((v >> (18 - 6 * i)) & 63) as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

fn rfc2822(unix: i64) -> String {
    const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    // Civil-from-days, Howard Hinnant's algorithm.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{}, {:02} {} {} {:02}:{:02}:{:02} +0000",
        DAYS[days.rem_euclid(7) as usize],
        day,
        MONTHS[(month - 1) as usize],
        year,
        secs / 3600,
        secs % 3600 / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corpus_is_reproducible_and_parseable() {
        assert_eq!(message(7, 123), message(7, 123));
        let engine = inlook_engine::Engine::open_in_memory().unwrap();
        for n in 0..200 {
            engine.import_raw("INBOX", n as u32 + 1, &message(7, n)).unwrap();
        }
        let page = engine.list("INBOX", None, 1).unwrap();
        assert!(page.items[0].subject.ends_with("#0"));
        assert_eq!(page.items[0].date, Some(1_796_083_200));
    }

    #[test]
    fn dates_are_valid_rfc2822() {
        assert_eq!(rfc2822(0), "Thu, 01 Jan 1970 00:00:00 +0000");
        assert_eq!(rfc2822(1_796_083_200), "Tue, 01 Dec 2026 00:00:00 +0000");
    }
}
