//! What iCloud Drive's and iCloud Photos' calls share (lots IC-03, IC-08): one JSON call to a
//! service of iCloud, the case of its failed answer, and a download from an address Apple gave,
//! written within the size Apple announced.

use std::io::{Read, Write};
use std::time::Duration;

use serde_json::Value;

use crate::auth::Client;
use crate::error::Error;
use crate::http::{Call, Method, Scope};

/// The slowest a transfer may be before it is given up: its time limit is its size at this
/// speed, and at least `MIN_TRANSFER`.
const SLOWEST: u64 = 32 * 1024;
const MIN_TRANSFER: Duration = Duration::from_secs(120);

/// The most redirects a download follows.
const MAX_REDIRECTS: usize = 3;

/// The time limit of a transfer of `size` bytes.
pub(crate) fn transfer_time(size: u64) -> Duration {
    MIN_TRANSFER.max(Duration::from_secs(size / SLOWEST))
}

/// The case of a failed answer of a service's call.
pub(crate) fn failure(step: &'static str, status: u16, body: &[u8]) -> Error {
    let text = String::from_utf8_lossy(&body[..body.len().min(4096)]);
    match status {
        // Without the PCS cookies of ADP's approval (rclone: « Missing PCS cookies », 421 or
        // 423), before the session's own expiry.
        _ if text.contains("PCS") || text.contains("ZONE_NOT_FOUND") => Error::Adp,
        401 | 421 | 423 | 450 => Error::Expired,
        // CloudKit's « private db access disabled for this account » is ADP too.
        403 if text.contains("ACCESS_DENIED") => Error::Adp,
        429 | 503 => Error::Refused,
        404 => Error::Gone,
        _ => Error::unexpected(step, status, ""),
    }
}

impl Client {
    /// One JSON call to a service of iCloud, its answer read within `limit`.
    pub(crate) fn service_call(
        &mut self,
        step: &'static str,
        method: Method,
        url: String,
        body: Option<Value>,
        limit: usize,
    ) -> Result<Value, Error> {
        if !self.endpoints().allows(&url) {
            return Err(Error::unexpected(step, 0, "address"));
        }
        let mut headers = self.icloud_headers();
        // iCloud.com sends its JSON as text, which spares a preflight (pyicloud, rclone).
        headers.retain(|(name, _)| *name != "Content-Type");
        headers.push(("Content-Type", "text/plain".to_owned()));
        let answer = self.http.send(Call {
            step,
            method,
            url,
            headers,
            body: body.map(|b| b.to_string().into_bytes()),
            scope: Scope::Icloud,
            limit,
            jar: &mut self.data.jar,
        })?;
        tracing::debug!(step, status = answer.status, "service");
        if !answer.ok() {
            return Err(failure(step, answer.status, &answer.body));
        }
        serde_json::from_slice(&answer.body)
            .map_err(|_| Error::unexpected(step, answer.status, "shape"))
    }

    /// Downloads `url` into `out`: the address checked, Apple's 330 or another redirect followed
    /// at most 3 times, no cookie sent, at most `size` bytes written and exactly `size` expected.
    /// `progress` gets the bytes written so far; `failed` says the case of a failed answer.
    pub(crate) fn fetch(
        &mut self,
        step: &'static str,
        url: String,
        size: u64,
        out: &mut dyn Write,
        progress: &mut dyn FnMut(u64),
        failed: fn(&'static str, u16, &[u8]) -> Error,
    ) -> Result<u64, Error> {
        let mut url = url;
        for _ in 0..MAX_REDIRECTS {
            if !self.endpoints().allows(&url) {
                return Err(Error::unexpected(step, 0, "address"));
            }
            let mut response = self
                .http
                .stream(Method::Get, &url, None, transfer_time(size))?;
            let status = response.status().as_u16();
            // Apple's odd redirect (rclone).
            if status == 330 || (300..400).contains(&status) {
                url = response
                    .headers()
                    .get("location")
                    .and_then(|l| l.to_str().ok())
                    .ok_or(Error::unexpected(step, status, "location"))?
                    .to_owned();
                continue;
            }
            if !(200..300).contains(&status) {
                let mut body = Vec::new();
                let _ = (&mut response).take(4096).read_to_end(&mut body);
                return Err(failed(step, status, &body));
            }
            let mut written = 0u64;
            let mut buffer = vec![0u8; 256 * 1024];
            loop {
                let read = response.read(&mut buffer).map_err(|_| Error::Offline)?;
                if read == 0 {
                    break;
                }
                written += read as u64;
                if written > size {
                    return Err(Error::unexpected(step, status, "too-large"));
                }
                out.write_all(&buffer[..read])
                    .map_err(|_| Error::unexpected(step, status, "write"))?;
                progress(written);
            }
            if written != size {
                return Err(Error::unexpected(step, status, "short"));
            }
            return Ok(written);
        }
        Err(Error::unexpected(step, 0, "redirects"))
    }
}
