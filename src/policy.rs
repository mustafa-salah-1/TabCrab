use url::Url;

pub fn public_url(raw: &str) -> Option<String> {
    let mut url = Url::parse(raw).ok()?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return None;
    }
    url.set_username("").ok()?;
    url.set_password(None).ok()?;
    url.set_query(None);
    url.set_fragment(None);
    Some(url.as_str().chars().take(1024).collect())
}

pub fn title(raw: &str) -> String {
    let lower = raw.to_ascii_lowercase();
    if ["cookie", "authorization", "bearer ", "password", "/devtools/browser/"]
        .iter().any(|needle| lower.contains(*needle))
    {
        return "[redacted]".into();
    }
    raw.chars().filter(|c| !c.is_control()).take(160).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_internal_targets_and_credentials() {
        for url in ["brave://password-manager", "chrome://settings/autofill",
                    "file:///Login%20Data", "data:text/plain,test", "about:blank"] {
            assert!(public_url(url).is_none());
        }
        assert_eq!(public_url("https://me:pw@example.org/a?key=private#fragment").unwrap(),
            "https://example.org/a");
        assert_eq!(title("Cookie: test"), "[redacted]");
    }
}
