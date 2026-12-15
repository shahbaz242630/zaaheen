//! Secret shapes found in developer files (ADR-SEC-059 item 7, security
//! review M6): instruction files and notes of AI coding tools can hold a
//! connection string or an `.env` line. Each check is narrow, with a near
//! miss test, so ordinary sentences about passwords and keys stay unflagged.

/// `true` when the text carries one of the developer secret shapes.
pub(super) fn is_dev_secret(text: &str) -> bool {
    has_env_secret(text)
        || text
            .split_whitespace()
            .any(|w| has_url_password(w) || has_connection_secret(w) || has_token_prefix(w))
}

/// `scheme://user:password@host` (or `redis://:password@host`): a URL whose
/// user part carries a password. `postgres://localhost/db` and
/// `https://user@host` have none.
fn has_url_password(word: &str) -> bool {
    let Some(start) = word.find("://") else {
        return false;
    };
    let rest = &word[start + 3..];
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let Some(at) = authority.rfind('@') else {
        return false;
    };
    authority[..at]
        .split_once(':')
        .is_some_and(|(_, pass)| !pass.is_empty())
}

/// Keys of a connection string whose value is a secret.
const CONNECTION_KEYS: [&str; 4] = ["password=", "pwd=", "accountkey=", "sharedaccesskey="];

/// `Server=x;User Id=sa;Password=y` or `a=1,AccountKey=y`: a `;` or `,`
/// separated part that sets a password or an account key. The plain
/// `password=x` word is already caught by the general check; this one finds
/// it inside a connection string.
fn has_connection_secret(word: &str) -> bool {
    if !word.contains([';', ',']) {
        return false;
    }
    let lower = word.to_lowercase();
    lower.split([';', ',']).any(|part| {
        let part = part.trim_matches(|c: char| matches!(c, '"' | '\'' | '`'));
        CONNECTION_KEYS.iter().any(|k| {
            part.strip_prefix(k)
                .is_some_and(|v| !v.is_empty() && !is_placeholder(v))
        })
    })
}

/// Name endings of an environment variable that holds a secret.
const ENV_ENDINGS: [&str; 7] = [
    "_key",
    "_secret",
    "_token",
    "_password",
    "_pass",
    "_pwd",
    "_apikey",
];

/// Names that end like a secret but are not one (database and cache keys).
const NOT_SECRET_ENDINGS: [&str; 5] = [
    "sort_key",
    "primary_key",
    "foreign_key",
    "partition_key",
    "cache_key",
];

/// `STRIPE_SECRET_KEY=value`, `export GITHUB_TOKEN="value"`,
/// `DB_PASSWORD = value`, `api_key: value`: a variable whose name ends in
/// `_KEY`, `_SECRET`, `_TOKEN`, `_PASSWORD`, `_PASS`, `_PWD` or `_APIKEY`,
/// set to a value. A reference (`$X`, `%X%`), a placeholder (`<your key>`,
/// `xxxx`, `your-key`) or a public key name is not.
fn has_env_secret(text: &str) -> bool {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.iter().enumerate().any(|(i, w)| {
        let next = |k: usize| words.get(i + k).copied().unwrap_or("");
        if let Some((name, value)) = w.split_once('=') {
            return env_pair(name, value);
        }
        if let Some(name) = w.strip_suffix(':') {
            // `api_key: value` reads like prose too ("api_key: to your
            // own"), so here the value must hold more than letters.
            let v = next(1);
            return v.chars().any(|c| !c.is_alphabetic()) && env_pair(name, v);
        }
        next(1) == "=" && env_pair(w, next(2))
    })
}

fn env_pair(name: &str, value: &str) -> bool {
    let name = name.trim_start_matches(['"', '\'', '`']);
    let value = value.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';'));
    let lower = name.to_ascii_lowercase();
    !name.is_empty()
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && ENV_ENDINGS
            .iter()
            .any(|e| lower.ends_with(e) && lower.len() > e.len())
        && !NOT_SECRET_ENDINGS.iter().any(|e| lower.ends_with(e))
        && !lower.contains("public")
        && !lower.contains("publishable")
        && !value.is_empty()
        && !is_placeholder(value)
}

/// A value that only points at a secret kept elsewhere, or stands in for
/// one (`xxxx`, `...`, `your-api-key`).
fn is_placeholder(value: &str) -> bool {
    value.starts_with(['$', '%', '<', '{', '['])
        || value.chars().all(|c| matches!(c, '.' | 'x' | 'X'))
        || value.to_ascii_lowercase().starts_with("your")
}

/// Case-sensitive token prefixes with the length and alphabet of the real
/// token after them, so `sg.example.com`, `npm_config_cache` and
/// `pypi-publish` are not taken for keys.
const PREFIXES: [(&str, usize); 4] = [
    ("SG.", 40),   // SendGrid: SG.<22>.<43>
    ("npm_", 30),  // npm access token: npm_<36>
    ("pypi-", 40), // PyPI API token: pypi-<macaroon>
    ("ya29.", 30), // Google OAuth access token
];

fn has_token_prefix(word: &str) -> bool {
    word.split(['=', ':']).any(|part| {
        let w = part.trim_matches(|c: char| matches!(c, '"' | '\'' | '`' | ',' | ';' | ')' | '('));
        PREFIXES.iter().any(|(p, min)| {
            w.strip_prefix(p).is_some_and(|rest| {
                rest.len() >= *min
                    && rest
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
                    && rest.chars().any(|c| c.is_ascii_digit())
            })
        })
    })
}

#[cfg(test)]
mod tests {
    use super::super::is_secret_like;

    /// Key-shaped samples are built at run time from low-entropy parts, so
    /// this file holds nothing a secret scanner takes for a real token.
    fn fake(parts: &[&str], body: &str) -> String {
        format!("{}{body}", parts.concat())
    }

    fn body(n: usize) -> String {
        "x1".repeat(n / 2)
    }

    #[test]
    fn url_userinfo_password() {
        let url = fake(
            &["postgres://admin", ":", "xxxx", "@db.example.com/app"],
            "",
        );
        assert!(is_secret_like(&format!("Connect with {url}")));
        assert!(!is_secret_like(
            "The user's database is postgres://localhost/db"
        ));
        assert!(!is_secret_like("Clone from https://user@example.com/repo"));
        assert!(!is_secret_like("Serve on http://[::1]:8080/health"));
    }

    #[test]
    fn connection_string_secrets() {
        let ado = fake(&["Server=db;User", " Id=sa;Pass", "word=aaaa1111;"], "");
        assert!(is_secret_like(&ado));
        let azure = fake(
            &[
                "DefaultEndpointsProtocol=https;AccountName=x;Account",
                "Key=aaaa1111",
            ],
            "",
        );
        assert!(is_secret_like(&azure));
        let bus = fake(&["Endpoint=sb://x/,SharedAccess", "Key=aaaa1111"], "");
        assert!(is_secret_like(&bus));
        assert!(!is_secret_like(
            "The user rotates the AccountKey, SharedAccessKey and Password monthly"
        ));
        assert!(!is_secret_like(
            "Server=db;Database=app;Trusted_Connection=yes"
        ));
        assert!(!is_secret_like("Server=db;Password=$DB_PASSWORD"));
    }

    #[test]
    fn env_lines() {
        for s in [
            fake(&["STRIPE_SECRET", "_KEY=aaaa1111"], ""),
            fake(&["export GITHUB", "_TOKEN=\"aaaa1111\""], ""),
            fake(&["DB_PASS", "WORD=aaaa1111"], ""),
            fake(&["APP_SEC", "RET='aaaa1111'"], ""),
        ] {
            assert!(is_secret_like(&s), "{s:?}");
        }
        for s in [
            "The user keeps API_KEY in their shell profile",
            "MONKEY=banana",
            "OPENAI_API_KEY=",
            "OPENAI_API_KEY=$OPENAI_API_KEY",
            "GITHUB_TOKEN=<your token>",
            "Set APP_TOKEN=%APP_TOKEN% on Windows",
            "_KEY=value",
        ] {
            assert!(!is_secret_like(s), "{s:?}");
        }
    }

    #[test]
    fn more_secret_shapes_review_l2() {
        for s in [
            fake(&["redis://", ":", "aaaa1111", "@cache:6379"], ""),
            fake(&["SMTP_PA", "SS=aaaa1111"], ""),
            fake(&["DB_PW", "D=aaaa1111"], ""),
            fake(&["MAPS_API", "KEY=aaaa1111"], ""),
            fake(&["api", "_key: aaaa1111"], ""),
            fake(&["DB_PASS", "WORD = aaaa1111"], ""),
        ] {
            assert!(is_secret_like(&s), "{s:?}");
        }
        for s in [
            "redis://localhost:6379/0",
            "redis://:@cache:6379",
            "Set api_key: to your own",
            "DB_PASSWORD = $DB_PASSWORD",
        ] {
            assert!(!is_secret_like(s), "{s:?}");
        }
    }

    #[test]
    fn key_names_and_placeholders_that_are_not_secrets_review_l3() {
        for s in [
            "SORT_KEY=date",
            "PRIMARY_KEY=id",
            "FOREIGN_KEY=user_id",
            "DYNAMO_PARTITION_KEY=pk",
            "CACHE_KEY=v2",
            "STRIPE_PUBLISHABLE_KEY=pk_demo",
            "NEXT_PUBLIC_API_KEY=demo",
            "API_KEY=xxxx",
            "API_KEY=...",
            "API_KEY=your-api-key",
            "API_TOKEN=YOUR_TOKEN_HERE",
        ] {
            assert!(!is_secret_like(s), "{s:?}");
        }
        for s in [
            fake(&["STRIPE_SECRET", "_KEY=aaaa1111"], ""),
            fake(&["SESSION_SEC", "RET=aaaa1111"], ""),
            fake(&["SIGNING_K", "EY=aaaa1111"], ""),
        ] {
            assert!(is_secret_like(&s), "{s:?}");
        }
    }

    #[test]
    fn token_prefixes() {
        for s in [
            fake(&["S", "G."], &format!("{}.{}", body(22), body(42))),
            fake(&["np", "m_"], &body(36)),
            fake(&["py", "pi-"], &body(60)),
            fake(&["ya", "29."], &body(60)),
            format!("token={}", fake(&["np", "m_"], &body(36))),
        ] {
            assert!(is_secret_like(&s), "{s:?}");
        }
        for s in [
            "The user lives in sg.example.com land",
            "Visit SG.gov.sg for news",
            "Set npm_config_cache to a local folder",
            "Uses pypi-publish in CI",
            "ya29.example is a test host",
        ] {
            assert!(!is_secret_like(s), "{s:?}");
        }
    }

    #[test]
    fn each_shape_is_found_by_its_own_check() {
        // Several samples above are also caught by the general key-run
        // check; these prove the new checks on their own.
        let url = fake(&["https://u", ":", "xxxx", "@host/"], "");
        assert!(super::has_url_password(&url));
        assert!(super::has_connection_secret(&fake(
            &["a=1;Pass", "word=h2"],
            ""
        )));
        assert!(super::has_env_secret(&fake(&["MY_TOK", "EN=h2"], "")));
        for (p, n) in [("SG.", 40), ("npm_", 30), ("pypi-", 40), ("ya29.", 30)] {
            assert!(super::has_token_prefix(&format!("{p}{}", body(n))), "{p}");
            assert!(
                !super::has_token_prefix(&format!("{p}{}", body(n - 2))),
                "{p}"
            );
        }
    }

    #[test]
    fn ordinary_sentences_about_secrets_stay_unflagged() {
        for s in [
            "The user uses a password manager",
            "How the user wants AI apps to work: never print secret values in logs",
            "How the user wants AI apps to work: keep tokens out of test fixtures",
            "The user stores the API key in the OS keychain",
        ] {
            assert!(!is_secret_like(s), "{s:?}");
        }
    }
}
