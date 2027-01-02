//! A conservative first pass over untrusted text, before it enters the
//! review buffer. This is deliberately separate from the final, exact text
//! chosen by the user. Human review is still needed, especially for names.

use std::net::IpAddr;

pub(crate) fn visible(c: char) -> bool {
    matches!(c, '\n' | '\t')
        || (!crate::text::invisible(c)
            && !matches!(c, '\u{200b}' | '\u{2060}' | '\u{feff}' | '\u{00ad}'))
}

/// Require the exact text to be readable at every review. Preserve normal
/// right-to-left text, joiners, tabs and both LF and CRLF line endings.
pub(crate) fn reviewable(text: &str) -> bool {
    text.split("\r\n").all(|part| part.chars().all(visible))
}

fn likely_secret(lower: &str) -> bool {
    if [
        "ghp_",
        "github_pat_",
        "glpat-",
        "sk-proj-",
        "sk-live-",
        "sk_live_",
        "xoxb-",
        "xoxp-",
        "authorization",
        "auth=",
        "bearer ",
        "basic ",
        "cookie",
        "password",
        "passwd",
        "contraseña",
        "secret",
        "private key",
        "token",
        "pin=",
        "x-auth-",
        "pwd=",
        "passphrase",
        "private-key",
        "clave de acceso",
        "database_url",
        "connectionstring",
        "oauth",
        "ssh-rsa ",
        "ssh-ed25519 ",
        "setenv ",
    ]
    .iter()
    .any(|word| lower.contains(word))
    {
        return true;
    }
    // Match short credential fields only as keys, including quoted JSON
    // keys and blanks before a separator. Keep words like “compass”.
    if lower.match_indices([':', '=']).any(|(i, _)| {
        let prefix =
            lower[..i].trim_end_matches(|c: char| c.is_whitespace() || matches!(c, '"' | '\''));
        matches!(
            prefix.rsplit(|c: char| !c.is_alphanumeric()).next(),
            Some("auth" | "pin" | "pwd" | "pass")
        )
    }) {
        return true;
    }
    let compact: String = lower.chars().filter(char::is_ascii_alphanumeric).collect();
    [
        "apikey",
        "accesskey",
        "privatekey",
        "sessionid",
        "clientsecret",
        "accesstoken",
        "machineid",
    ]
    .iter()
    .any(|name| compact.contains(name))
}

fn sensitive(word: &str) -> bool {
    let raw = word.trim_matches(['"', '\'', '(', ')', '<', '>', ';', ',', '[', ']']);
    if raw.contains('@')
        || raw.contains("://")
        || raw.contains("/home/")
        || raw.contains("/root/")
        || raw.contains("/run/user/")
        || raw.contains("/media/")
        || raw.contains("/mnt/")
        || raw.contains("~/")
        || raw.contains("/tmp/")
        || raw.contains("/Users/")
        || raw.contains("C:\\Users\\")
    {
        return true;
    }
    raw.split(['=', '/', '(', ')', ',', ';', '"', '?', '#', '&'])
        .any(address)
        || raw
            .split(|c: char| !c.is_ascii_alphanumeric() && !matches!(c, '_' | '-'))
            .any(|v| v.len() >= 32 && v.bytes().any(|c| c.is_ascii_digit()))
}

fn address(value: &str) -> bool {
    let host = value
        .split('%')
        .next()
        .unwrap_or("")
        .trim_matches(['[', ']', '.']);
    if host.parse::<IpAddr>().is_ok() {
        return true;
    }
    if let Some((ip, port)) = host.rsplit_once(':') {
        if port.parse::<u16>().is_ok() && ip.trim_matches(['[', ']']).parse::<IpAddr>().is_ok() {
            return true;
        }
    }
    let mut parts = host.split([':', '-']);
    parts.clone().count() == 6
        && parts.all(|part| part.len() == 2 && part.bytes().all(|c| c.is_ascii_hexdigit()))
}

/// Mask a complete line when a secret or path might span whitespace. Inline
/// substitution of only the first token can leave part of a password, URL
/// or file name visible. Also mask multi-line private keys.
pub(super) fn mask(input: &str, replacement: &str) -> String {
    let mut block = false;
    input
        .split('\n')
        .map(|line| {
            let cleaned: String = line.chars().filter(|c| visible(*c)).collect();
            let lower = cleaned.to_lowercase();
            if lower.contains("-----begin ") && lower.contains("private key") {
                block = true;
            }
            if block {
                if lower.contains("-----end ") && lower.contains("private key") {
                    block = false;
                }
                return replacement.to_owned();
            }
            if likely_secret(&lower) || cleaned.split_whitespace().any(sensitive) {
                replacement.to_owned()
            } else {
                cleaned
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn imported_secrets_do_not_enter_the_review_buffer() {
        for sample in [
            "code=401 Authorization: Bearer abc",
            "api-key = keep this private",
            "ghp_notarealtoken",
            "error writing /home/person/Secret Document.pdf",
            "Failed to read https://host/path?value=abc",
            "Contact someone@example.invalid",
            "ip=192.0.2.1:8080",
            "[2001:db8::1]:1234",
            "00:1A:22:33:44:BB",
            "Address=(192.0.2.0/24)",
            "CONTRASEÑA de acceso",
            "fe80::d00f%ethernet",
            "remote=[2001:db8::2]:8080/api",
            "failed /Users/private/file",
            "ip=192.0.2.1.",
            "token: hello world",
            "API\u{200b}KEY=abc",
            "/run/user/1001/aster",
            "pw Password PLEASE",
            "report: pin : 1111",
            "entry PWD = short",
            "{\"auth\":\"short\"}",
            "pass=short value",
        ] {
            assert_eq!(mask(sample, "-"), "-", "{sample}");
        }
        assert_eq!(
            mask(
                "ok\n-----BEGIN RSA PRIVATE KEY-----\nshort\n-----END RSA PRIVATE KEY-----\nafter",
                "-"
            ),
            "ok\n-\n-\n-\nafter"
        );
    }

    #[test]
    fn plain_diagnostics_and_multilingual_text_survive() {
        assert_eq!(
            mask("compass: available\nnext pass in 3 min", "-"),
            "compass: available\nnext pass in 3 min"
        );
        let sample = "Error del ratón\nRAM  302 MiB / 8 GiB\nGPU  NVIDIA · 70%\n⚠ HDR10 unavailable\n12:33:00 · session ended";
        assert_eq!(mask(sample, "-"), sample);
        assert_eq!(
            mask("log\u{202e}\u{2067}\u{00ad}line\u{0}\r", "-"),
            "logline"
        );
    }
}
