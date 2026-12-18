//! HTTPS to Apple: the addresses, the session's cookies, one call with its bounds. Every
//! address is checked (ADR 0077, « Trust in what comes from Apple »): the fixed ones are ours,
//! a service's comes from Apple and is used only in `https` on Apple's hosts. Cookies go to the
//! side that set them only: Apple's sign-in (`Scope::Apple`) or iCloud (`Scope::Icloud`); a
//! download host gets none. Nothing here logs a header, a cookie or a body.

use std::io::Read as _;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::error::Error;

/// Longest wait for a connection, and for a whole call of the sign-in or a listing.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);
const CALL_TIMEOUT: Duration = Duration::from_secs(30);

/// The browser iCloud.com's pages are made for: Apple's sign-in refuses others. rclone's.
pub const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.3.1 Safari/605.1.15";

/// The most cookies kept, and their bounds.
const MAX_COOKIES: usize = 128;
const MAX_COOKIE_NAME: usize = 128;
const MAX_COOKIE_VALUE: usize = 8192;

/// The hosts a service's or a download's address may name, with their China twins.
const APPLE_HOSTS: [&str; 6] = [
    ".icloud.com",
    ".icloud-content.com",
    ".apple.com",
    ".icloud.com.cn",
    ".icloud-content.com.cn",
    ".apple.com.cn",
];

/// Where the client speaks.
#[derive(Clone, PartialEq, Eq)]
pub struct Endpoints {
    /// Apple's sign-in: `https://idmsa.apple.com/appleauth/auth`.
    pub auth: String,
    /// iCloud's setup: `https://setup.icloud.com/setup/ws/1`.
    pub setup: String,
    /// iCloud.com: the origin of every call.
    pub home: String,
    /// Calendars' CalDAV, with the app-specific password: `https://caldav.icloud.com`.
    pub caldav: String,
    /// Contacts' CardDAV: `https://contacts.icloud.com`.
    pub carddav: String,
    /// The fake server of the tests, in plain HTTP on 127.0.0.1.
    local: bool,
}

impl std::fmt::Debug for Endpoints {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Endpoints")
            .field("setup", &self.setup)
            .field("local", &self.local)
            .finish()
    }
}

impl Endpoints {
    /// Apple's.
    pub fn apple() -> Self {
        Self {
            auth: "https://idmsa.apple.com/appleauth/auth".to_owned(),
            setup: "https://setup.icloud.com/setup/ws/1".to_owned(),
            home: "https://www.icloud.com".to_owned(),
            caldav: "https://caldav.icloud.com".to_owned(),
            carddav: "https://contacts.icloud.com".to_owned(),
            local: false,
        }
    }

    /// The fake server's at `base` (`http://127.0.0.1:PORT`): for the tests only.
    #[cfg(any(test, feature = "fake"))]
    pub fn local(base: &str) -> Self {
        Self {
            auth: format!("{base}/appleauth/auth"),
            setup: format!("{base}/setup/ws/1"),
            home: base.to_owned(),
            caldav: format!("{base}/caldav"),
            carddav: format!("{base}/carddav"),
            local: true,
        }
    }

    /// Whether an address Apple gave may be called: `https` on Apple's hosts, or the fake
    /// server's own address in the tests.
    pub fn allows(&self, url: &str) -> bool {
        if self.local {
            return url.starts_with("http://127.0.0.1:");
        }
        let Some(rest) = url.strip_prefix("https://") else {
            return false;
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.contains('@') {
            return false;
        }
        let host = match authority.rsplit_once(':') {
            Some((host, port)) if port.chars().all(|c| c.is_ascii_digit()) => host,
            _ => authority,
        };
        let host = host.to_ascii_lowercase();
        !host.is_empty()
            && host
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
            && APPLE_HOSTS.iter().any(|suffix| host.ends_with(suffix))
    }
}

impl Endpoints {
    /// Whether `url` is on an iCloud host, which gets iCloud's cookies (an upload's address on
    /// `*.icloud.com` does; a download's on `*.icloud-content.com` does not).
    pub fn icloud_host(&self, url: &str) -> bool {
        if self.local {
            return self.allows(url);
        }
        self.allows(url) && {
            let rest = url.trim_start_matches("https://");
            let host = rest.split(['/', '?', '#', ':']).next().unwrap_or("");
            host.ends_with(".icloud.com") || host.ends_with(".icloud.com.cn")
        }
    }
}

/// Which side of Apple a cookie belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    /// Apple's sign-in (`idmsa.apple.com`).
    Apple,
    /// iCloud (`setup.icloud.com` and the services).
    Icloud,
    /// A download or an upload's host: no cookie goes there.
    None,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Cookie {
    pub scope: Scope,
    pub name: String,
    pub value: String,
}

/// The session's cookies.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jar {
    cookies: Vec<Cookie>,
}

impl std::fmt::Debug for Jar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Jar({} cookies, [redacted])", self.cookies.len())
    }
}

impl Jar {
    /// The `Cookie` header for `scope`, if any.
    fn header(&self, scope: Scope) -> Option<String> {
        if scope == Scope::None {
            return None;
        }
        let text = self
            .cookies
            .iter()
            .filter(|c| c.scope == scope)
            .map(|c| format!("{}={}", c.name, c.value))
            .collect::<Vec<_>>()
            .join("; ");
        (!text.is_empty()).then_some(text)
    }

    /// The value of the cookie `name` of `scope`.
    pub fn value(&self, scope: Scope, name: &str) -> Option<&str> {
        self.cookies
            .iter()
            .find(|c| c.scope == scope && c.name == name)
            .map(|c| c.value.as_str())
    }

    /// Whether `scope` has the cookie `name`.
    pub fn has(&self, scope: Scope, name: &str) -> bool {
        self.cookies
            .iter()
            .any(|c| c.scope == scope && c.name == name)
    }

    pub fn is_empty(&self) -> bool {
        self.cookies.is_empty()
    }

    /// Takes one `Set-Cookie` header: kept, replaced, or removed when it expires it.
    pub(crate) fn take(&mut self, scope: Scope, header: &str) {
        if scope == Scope::None {
            return;
        }
        let mut parts = header.split(';');
        let Some((name, value)) = parts.next().and_then(|pair| pair.split_once('=')) else {
            return;
        };
        let (name, value) = (name.trim(), value.trim());
        let printable = |text: &str| {
            text.bytes()
                .all(|b| b.is_ascii_graphic() && b != b';' && b != b',')
        };
        if name.is_empty()
            || name.len() > MAX_COOKIE_NAME
            || value.len() > MAX_COOKIE_VALUE
            || !printable(name)
            || !(value.is_empty() || printable(value))
        {
            return;
        }
        let expired = value.is_empty()
            || parts.any(|attribute| {
                let attribute = attribute.trim().to_ascii_lowercase();
                attribute
                    .strip_prefix("max-age=")
                    .is_some_and(|age| age.trim().starts_with('-') || age.trim() == "0")
                    || (attribute.starts_with("expires=") && attribute.contains("1970"))
            });
        self.cookies
            .retain(|c| !(c.scope == scope && c.name == name));
        if !expired && self.cookies.len() < MAX_COOKIES {
            self.cookies.push(Cookie {
                scope,
                name: name.to_owned(),
                value: value.to_owned(),
            });
        }
    }

    /// Forgets the cookies of `scope`.
    pub(crate) fn clear(&mut self, scope: Scope) {
        self.cookies.retain(|c| c.scope != scope);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Method {
    Get,
    Post,
    Put,
    /// WebDAV's (RFC 4918) and CalDAV's (RFC 4791), for calendars and contacts.
    Propfind,
    Report,
}

impl Method {
    fn of(
        self,
        client: &reqwest::blocking::Client,
        url: &str,
    ) -> reqwest::blocking::RequestBuilder {
        match self {
            Self::Get => client.get(url),
            Self::Post => client.post(url),
            Self::Put => client.put(url),
            Self::Propfind => client.request(
                reqwest::Method::from_bytes(b"PROPFIND").unwrap_or(reqwest::Method::GET),
                url,
            ),
            Self::Report => client.request(
                reqwest::Method::from_bytes(b"REPORT").unwrap_or(reqwest::Method::GET),
                url,
            ),
        }
    }
}

/// One call.
pub(crate) struct Call<'a> {
    pub step: &'static str,
    pub method: Method,
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    pub scope: Scope,
    /// The longest answer read.
    pub limit: usize,
    pub jar: &'a mut Jar,
}

/// A body to stream: the body, its content type, the side whose cookies go with it, the jar.
pub(crate) type Streamed<'a> = (reqwest::blocking::Body, String, Scope, &'a Jar);

/// An answer, read whole within its bound.
pub(crate) struct Answer {
    pub status: u16,
    headers: reqwest::header::HeaderMap,
    pub body: Vec<u8>,
}

impl Answer {
    /// A header's value, if it is text.
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .filter(|v| !v.is_empty())
    }

    pub fn ok(&self) -> bool {
        (200..300).contains(&self.status)
    }
}

/// The HTTP client.
pub(crate) struct Http {
    client: reqwest::blocking::Client,
}

impl Http {
    pub fn new(endpoints: &Endpoints) -> Result<Self, Error> {
        let builder = reqwest::blocking::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .connect_timeout(CONNECT_TIMEOUT)
            .timeout(CALL_TIMEOUT)
            .user_agent(USER_AGENT);
        // The TLS backend is set even for the fake server's plain HTTP: reqwest needs one.
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let roots = rustls_platform_verifier::Verifier::new(provider.clone())
            .map_err(|_| Error::unexpected("tls", 0, "roots"))?;
        let tls = rustls::ClientConfig::builder_with_provider(provider)
            .with_safe_default_protocol_versions()
            .map_err(|_| Error::unexpected("tls", 0, "versions"))?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(roots))
            .with_no_client_auth();
        let builder = builder
            .tls_backend_preconfigured(tls)
            .https_only(!endpoints.local);
        let client = builder
            .build()
            .map_err(|_| Error::unexpected("http", 0, "client"))?;
        Ok(Self { client })
    }

    /// A transfer: `url` called with `body`, if any, within `time`; the answer is read by the
    /// caller. Download hosts get no cookie (`body` names the side for an upload).
    pub fn stream(
        &self,
        method: Method,
        url: &str,
        body: Option<Streamed<'_>>,
        time: Duration,
    ) -> Result<reqwest::blocking::Response, Error> {
        let mut request = method.of(&self.client, url).timeout(time);
        if let Some((body, content_type, scope, jar)) = body {
            if let Some(cookies) = jar.header(scope) {
                request = request.header("Cookie", cookies);
            }
            request = request.header("Content-Type", content_type).body(body);
        }
        request.send().map_err(|error| {
            tracing::info!(timeout = error.is_timeout(), "transfer: no answer");
            Error::Offline
        })
    }

    /// Sends `call`, its cookies with it; takes the cookies of the answer, and reads it within
    /// its bound. A network failure is `Offline`; an answer too long is unexpected.
    pub fn send(&self, call: Call<'_>) -> Result<Answer, Error> {
        let mut request = call.method.of(&self.client, &call.url);
        for (name, value) in &call.headers {
            request = request.header(*name, value);
        }
        if let Some(cookies) = call.jar.header(call.scope) {
            request = request.header("Cookie", cookies);
        }
        if let Some(body) = call.body {
            request = request.body(body);
        }
        let response = request.send().map_err(|error| {
            tracing::info!(step = call.step, timeout = error.is_timeout(), "no answer");
            Error::Offline
        })?;
        let status = response.status().as_u16();
        for value in response.headers().get_all("set-cookie") {
            if let Ok(value) = value.to_str() {
                call.jar.take(call.scope, value);
            }
        }
        let headers = response.headers().clone();
        let mut body = Vec::new();
        let limit = u64::try_from(call.limit).unwrap_or(u64::MAX);
        response
            .take(limit.saturating_add(1))
            .read_to_end(&mut body)
            .map_err(|_| Error::Offline)?;
        if body.len() > call.limit {
            return Err(Error::unexpected(call.step, status, "too-large"));
        }
        Ok(Answer {
            status,
            headers,
            body,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_apples_hosts_in_https_are_called() {
        let apple = Endpoints::apple();
        for good in [
            "https://p42-drivews.icloud.com:443/retrieveItemDetailsInFolders",
            "https://cvws.icloud-content.com/B/abc",
            "https://setup.icloud.com/setup/ws/1",
            "https://p42-ckdatabasews.icloud.com.cn",
        ] {
            assert!(apple.allows(good), "{good}");
        }
        for bad in [
            "http://p42-drivews.icloud.com/",
            "https://icloud.com.evil.org/",
            "https://evilicloud.com/",
            "https://user@p42.icloud.com/",
            "https://p42.icloud.com:x@evil.org/",
            "https://127.0.0.1:443/",
            "ftp://p42.icloud.com/",
            "https://",
        ] {
            assert!(!apple.allows(bad), "{bad}");
        }
        let local = Endpoints::local("http://127.0.0.1:4000");
        assert!(local.allows("http://127.0.0.1:4000/drivews"));
        assert!(!local.allows("https://p42-drivews.icloud.com/"));
    }

    #[test]
    fn cookies_are_kept_by_side_replaced_and_expired() {
        let mut jar = Jar::default();
        jar.take(
            Scope::Icloud,
            "X-APPLE-WEBAUTH-TOKEN=\"v=2:t=abc\"; Domain=.icloud.com; Path=/; Secure; HttpOnly",
        );
        jar.take(Scope::Icloud, "X-APPLE-DS-WEB-SESSION-TOKEN=one; Path=/");
        jar.take(Scope::Apple, "aasp=xyz; Domain=idmsa.apple.com");
        assert_eq!(
            jar.header(Scope::Icloud).as_deref(),
            Some("X-APPLE-WEBAUTH-TOKEN=\"v=2:t=abc\"; X-APPLE-DS-WEB-SESSION-TOKEN=one")
        );
        assert_eq!(jar.header(Scope::Apple).as_deref(), Some("aasp=xyz"));
        assert_eq!(jar.header(Scope::None), None);
        jar.take(Scope::Icloud, "X-APPLE-DS-WEB-SESSION-TOKEN=two");
        jar.take(Scope::Icloud, "X-APPLE-WEBAUTH-TOKEN=gone; Max-Age=0");
        assert_eq!(
            jar.header(Scope::Icloud).as_deref(),
            Some("X-APPLE-DS-WEB-SESSION-TOKEN=two")
        );
        jar.take(Scope::Icloud, "X-APPLE-DS-WEB-SESSION-TOKEN=; Path=/");
        jar.take(
            Scope::Icloud,
            "old=x; Expires=Thu, 01 Jan 1970 00:00:00 GMT",
        );
        assert_eq!(jar.header(Scope::Icloud), None);
        // Nothing that would break the header.
        jar.take(Scope::Icloud, "bad name=x");
        jar.take(Scope::Icloud, "a=b\r\nX-Injected: 1");
        jar.take(
            Scope::Icloud,
            &format!("big={}", "x".repeat(MAX_COOKIE_VALUE + 1)),
        );
        assert_eq!(jar.header(Scope::Icloud), None);
        assert!(format!("{jar:?}").contains("redacted"));
        assert!(!format!("{jar:?}").contains("aasp"));
    }

    #[test]
    fn the_jar_is_bounded() {
        let mut jar = Jar::default();
        for i in 0..MAX_COOKIES + 10 {
            jar.take(Scope::Icloud, &format!("c{i}=v"));
        }
        assert_eq!(jar.cookies.len(), MAX_COOKIES);
    }
}
