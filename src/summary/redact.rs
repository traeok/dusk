use regex::{Captures, Regex};
use std::{net::Ipv6Addr, sync::LazyLock};

// Match whole credentials before their contents can be mistaken for addresses.
static SECRETS: LazyLock<[(Regex, &str); 6]> = LazyLock::new(|| {
    [
        (
            Regex::new(r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?(?:-----END [A-Z0-9 ]*PRIVATE KEY-----|\z)").unwrap(),
            "[private key]",
        ),
        (
            Regex::new(r#"(?i)(\b[a-z][a-z0-9+.-]*://)[^\s/@:]+:[^\s/@]+@"#).unwrap(),
            "${1}[redacted]@",
        ),
        (
            Regex::new(r"(?i)\b((?:set-)?cookie[ \t]*:)[^\r\n]*").unwrap(),
            "${1} [redacted]",
        ),
        (
            Regex::new(r#"(?ix)
                (\b(?:[a-z0-9_-]*[_-])?
                    (?:api[\x20_-]?key|access[\x20_-]?key(?:[\x20_-]?id)?|(?:client[\x20_-]?)?secret(?:[\x20_-]?key)?|
                       (?:(?:access|auth|refresh|session|id)[\x20_-]?)?token|password|passwd|pwd|
                       authorization|cookie|session[\x20_-]?id)
                    ["']?\s*[:=]\s*|--(?:token|api-key|password|secret)\s+)
                (?:(?:bearer|basic)\s+)?
                (?:"(?:\\.|[^"\\\r\n])*"|'(?:\\.|[^'\\\r\n])*'|[^\s,;\]}&\#)]+)
            "#).unwrap(),
            "${1}[redacted]",
        ),
        (
            Regex::new(r"(?i)\b(?:bearer|basic)\s+[a-z0-9._~+/=-]+").unwrap(),
            "[redacted]",
        ),
        (
            Regex::new(r"\b(?:gh[pousr]_|github_pat_|sk-|sk_(?:live|test)_|xox[baprs]-|AIza|AKIA|ASIA|glpat-)[a-zA-Z0-9_-]{8,}|\beyJ[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+\.[a-zA-Z0-9_-]+").unwrap(),
            "[redacted]",
        ),
    ]
});

static IPV6: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:[a-f0-9]{0,4}:){2,7}[a-f0-9]{0,4}(?:\.[0-9]{1,3}){0,3}").unwrap()
});

static IPV4: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:[0-9]{1,3}\.){3}[0-9]{1,3}\b").unwrap());

pub(super) fn redact(text: &str) -> String {
    let mut output = text.to_owned();
    for (pattern, replacement) in SECRETS.iter() {
        if pattern.is_match(&output) {
            output = pattern.replace_all(&output, *replacement).into_owned();
        }
    }
    // Parsing avoids treating clock times and other colon-separated text as IPs.
    output = IPV6
        .replace_all(&output, |capture: &Captures| {
            let address = &capture[0];
            if address.parse::<Ipv6Addr>().is_ok() {
                "[ip]".to_owned()
            } else {
                address.to_owned()
            }
        })
        .into_owned();
    IPV4.replace_all(&output, "[ip]").into_owned()
}

#[test]
fn masks_addresses_and_tokens_inside_urls() {
    let text = "https://192.0.2.1:8443/api?token=secret&next=example.org\n\
                https://[2001:db8::1]/path\n\
                https://api.example.org/?access_token=hidden#section";
    assert_eq!(
        redact(text),
        "https://[ip]:8443/api?token=[redacted]&next=example.org\n\
         https://[[ip]]/path\n\
         https://api.example.org/?access_token=[redacted]#section"
    );
}
