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
    if [
        "cookie",
        "authorization",
        "bearer ",
        "password",
        "/devtools/browser/",
    ]
    .iter()
    .any(|needle| lower.contains(*needle))
    {
        return "[redacted]".into();
    }
    raw.chars().filter(|c| !c.is_control()).take(160).collect()
}

use crate::Result;
use std::{collections::HashSet, env, path::PathBuf};

#[derive(Clone, Default, PartialEq, Eq)]
enum OriginScope {
    #[default]
    None,
    Single(String),
    AnyHttp,
}

#[derive(Clone, Default)]
pub struct Access {
    grants: HashSet<String>,
    origin: OriginScope,
    root: Option<PathBuf>,
    pub encoder: Option<PathBuf>,
    pub tab_markers: bool,
}

fn parse_origin(value: &str) -> Result<OriginScope> {
    if value.trim() == "*" {
        return Ok(OriginScope::AnyHttp);
    }
    let url = http(value)?;
    if url.path() != "/" || url.query().is_some() || url.fragment().is_some() {
        return Err("BROWSER_ORIGIN must be a single HTTP(S) origin or *");
    }
    Ok(OriginScope::Single(url.origin().ascii_serialization()))
}

impl Access {
    pub fn load() -> Result<Self> {
        let mut access = Self::default();
        for item in env::var("BROWSER_ALLOW")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
        {
            match item {
                "" => continue,
                "mutate" | "sensitive" | "file" | "network" | "script" => {
                    access.grants.insert(item.to_owned());
                }
                _ => return Err("Unknown BROWSER_ALLOW grant"),
            }
        }
        if !access.grants.is_empty() {
            let value = env::var("BROWSER_ORIGIN")
                .map_err(|_| "Set BROWSER_ORIGIN for privileged access")?;
            access.origin = parse_origin(&value)?;
        }
        if access.has("file") {
            let dir = env::var_os("BROWSER_FILE_ROOT")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute() && p.is_dir())
                .ok_or("Set an absolute BROWSER_FILE_ROOT directory")?;
            access.root = Some(dir.canonicalize().map_err(|_| "Invalid file root")?);
        }
        if access.has("file")
            && let Some(path) = env::var_os("BROWSER_FFMPEG")
        {
            let path = PathBuf::from(path);
            if !path.is_absolute() || !path.is_file() {
                return Err("Expected an absolute BROWSER_FFMPEG executable");
            }
            access.encoder = Some(path);
            access.grants.insert("encoder".into());
        }
        access.tab_markers =
            access.has("mutate") && env::var("BROWSER_TAB_MARKERS").as_deref() != Ok("0");
        Ok(access)
    }

    pub fn has(&self, name: &str) -> bool {
        self.grants.contains(name)
    }

    pub fn check(&self, raw: &str) -> Result<()> {
        let origin = http(raw)?.origin().ascii_serialization();
        match &self.origin {
            OriginScope::AnyHttp => Ok(()),
            OriginScope::Single(allowed) if allowed == &origin => Ok(()),
            _ => Err("Outside the granted origin"),
        }
    }

    pub fn path(&self, raw: &str, new: bool) -> Result<PathBuf> {
        const BAD: &str = "File must be directly inside the granted directory, without symlinks";
        let root = self.root.as_ref().ok_or("File access disabled")?;
        let path = root.join(raw);
        if path.parent() != Some(root.as_path()) || path.file_name().is_none() {
            return Err(BAD);
        }
        if !new {
            let meta = path.symlink_metadata().map_err(|_| BAD)?;
            if !meta.is_file() || meta.len() > 16 * 1024 * 1024 {
                return Err(BAD);
            }
        }
        Ok(path)
    }

    pub fn save(&self, raw: &str, data: &[u8]) -> Result<()> {
        use std::{fs::OpenOptions, io::Write};
        let path = self.path(raw, true)?;
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        opts.open(path)
            .and_then(|mut f| f.write_all(data))
            .map_err(|_| "Cannot create file. Choose a new name.")
    }
}

pub fn http(raw: &str) -> Result<Url> {
    let url = Url::parse(raw).map_err(|_| "Invalid URL")?;
    if !matches!(url.scheme(), "http" | "https")
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("Expected an HTTP(S) URL without credentials");
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn excludes_internal_targets_and_credentials() {
        for url in [
            "browser://password-manager",
            "chrome://settings/autofill",
            "file:///Login%20Data",
            "data:text/plain,test",
            "about:blank",
        ] {
            assert!(public_url(url).is_none());
        }
        assert_eq!(
            public_url("https://me:pw@example.org/a?key=private#fragment").unwrap(),
            "https://example.org/a"
        );
        assert_eq!(title("Cookie: test"), "[redacted]");
    }

    #[test]
    fn origin_scope_restricts_or_allows_only_http_urls() {
        let single = Access {
            origin: parse_origin("https://example.org").unwrap(),
            ..Default::default()
        };
        assert!(single.check("https://example.org/path").is_ok());
        assert!(single.check("https://other.example/path").is_err());

        let any = Access {
            origin: parse_origin("*").unwrap(),
            ..Default::default()
        };
        assert!(any.check("https://example.org/path").is_ok());
        assert!(any.check("http://127.0.0.1:3000/").is_ok());
        for blocked in [
            "browser://password-manager",
            "chrome://settings/autofill",
            "file:///Login%20Data",
            "https://user:pass@example.org/",
            "javascript:alert(1)",
        ] {
            assert!(any.check(blocked).is_err(), "{blocked}");
        }
        assert!(parse_origin("https://example.org/subpath").is_err());
    }
}
