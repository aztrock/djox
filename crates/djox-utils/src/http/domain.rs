//! Whether a host is one of the allowed ones (`ALLOWED_HOSTS`, CSRF origins).
//! A security check.

/// Whether `host` is `pattern`, or, for a pattern starting with a period
/// (`".example.com"`), that domain or any subdomain of it. The pattern is
/// lowercased first; the host is compared as it is.
pub fn is_same_domain(host: &str, pattern: &str) -> bool {
    matches_lowercase_pattern(host.as_bytes(), pattern.to_lowercase().as_bytes())
}

/// The comparison itself, on bytes of UTF-8 and a pattern already lowercased.
///
/// The Python extension calls this one: it lowercases with Python's own
/// `lower()`, whose Unicode version may not be Rust's.
pub fn matches_lowercase_pattern(host: &[u8], pattern: &[u8]) -> bool {
    match pattern.first() {
        None => false,
        // `&pattern[1..]` is Python's `pattern[1:]`.
        Some(b'.') => host.ends_with(pattern) || host == &pattern[1..],
        Some(_) => host == pattern,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // IsSameDomainTests.test_good
    #[test]
    fn a_host_matches_its_name_or_a_wildcard() {
        for (host, pattern) in [
            ("example.com", "example.com"),
            ("example.com", ".example.com"),
            ("foo.example.com", ".example.com"),
            ("example.com:8888", "example.com:8888"),
            ("example.com:8888", ".example.com:8888"),
            ("foo.example.com:8888", ".example.com:8888"),
            ("example.com", "EXAMPLE.com"),
        ] {
            assert!(is_same_domain(host, pattern), "{host} {pattern}");
        }
    }

    // IsSameDomainTests.test_bad
    #[test]
    fn other_hosts_do_not_match() {
        for (host, pattern) in [
            ("example2.com", "example.com"),
            ("foo.example.com", "example.com"),
            ("example.com:9999", "example.com:8888"),
            ("foo.example.com:8888", ""),
            ("EXAMPLE.com", "example.com"),
            ("badexample.com", ".example.com"),
        ] {
            assert!(!is_same_domain(host, pattern), "{host} {pattern}");
        }
    }
}
