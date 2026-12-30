//! HTTPS GET through WinHTTP.
//!
//! WinHTTP is used rather than a Rust HTTP client for the same reason the rest of
//! this crate declares its own Win32 calls: the network is needed for one
//! feature - naming a disc and finding its cover - and the operating system
//! already ships a client with its own trust store, proxy configuration and TLS.
//! No certificate store is duplicated and no TLS stack is compiled in.
//!
//! The caller supplies the host and the path separately, so this module never
//! parses a caller's URL and cannot be pointed at a different host by a crafted
//! path. Requests are GET only: nothing here can send a body or change a server.
//!
//! Redirects are followed here rather than by WinHTTP. The cover-art archive
//! answers with a redirect to the archive itself, and doing that by hand keeps
//! the behaviour visible: at most four hops, https only, and the location is the
//! only thing taken from the response.

#[cfg(windows)]
use std::{io, ptr};

#[cfg(windows)]
use anyhow::{anyhow, Context};
use anyhow::{bail, Result};

/// The largest response that will be accepted, in bytes.
///
/// A disc lookup is tens of kilobytes and a cover a few hundred. The limit is a
/// refusal to grow without bound on a server that never stops writing, not a
/// claim about how large a catalogue answer is.
pub const DEFAULT_LIMIT: usize = 4 * 1024 * 1024;

/// How many redirects a single request may take.
#[cfg(windows)]
const MAX_REDIRECTS: usize = 4;

/// One response, with the status kept apart from the body.
#[derive(Debug)]
pub struct Response {
    pub status: u16,
    pub body: Vec<u8>,
    /// Where the server said to go instead, when it answered with a redirect.
    pub location: Option<String>,
}

impl Response {
    pub fn is_success(&self) -> bool {
        (200..300).contains(&self.status)
    }

    #[cfg(windows)]
    fn is_redirect(&self) -> bool {
        matches!(self.status, 301 | 302 | 303 | 307 | 308)
    }
}

#[cfg(windows)]
mod bindings {
    use std::ffi::c_void;

    pub type Handle = *mut c_void;

    pub const ACCESS_TYPE_DEFAULT_PROXY: u32 = 0;
    pub const FLAG_SECURE: u32 = 0x0080_0000;
    pub const QUERY_STATUS_CODE: u32 = 19;
    pub const QUERY_LOCATION: u32 = 33;
    pub const QUERY_FLAG_NUMBER: u32 = 0x2000_0000;

    #[link(name = "winhttp")]
    extern "system" {
        pub fn WinHttpOpen(
            agent: *const u16,
            access_type: u32,
            proxy: *const u16,
            bypass: *const u16,
            flags: u32,
        ) -> Handle;
        pub fn WinHttpConnect(
            session: Handle,
            server: *const u16,
            port: u16,
            reserved: u32,
        ) -> Handle;
        pub fn WinHttpOpenRequest(
            connect: Handle,
            verb: *const u16,
            object: *const u16,
            version: *const u16,
            referrer: *const u16,
            accept_types: *const *const u16,
            flags: u32,
        ) -> Handle;
        pub fn WinHttpSendRequest(
            request: Handle,
            headers: *const u16,
            headers_len: u32,
            optional: *mut c_void,
            optional_len: u32,
            total_len: u32,
            context: usize,
        ) -> i32;
        pub fn WinHttpReceiveResponse(request: Handle, reserved: *mut c_void) -> i32;
        pub fn WinHttpQueryHeaders(
            request: Handle,
            info_level: u32,
            name: *const u16,
            buffer: *mut c_void,
            buffer_len: *mut u32,
            index: *mut u32,
        ) -> i32;
        pub fn WinHttpReadData(
            request: Handle,
            buffer: *mut c_void,
            to_read: u32,
            read: *mut u32,
        ) -> i32;
        pub fn WinHttpSetTimeouts(
            handle: Handle,
            resolve: i32,
            connect: i32,
            send: i32,
            receive: i32,
        ) -> i32;
        pub fn WinHttpCloseHandle(handle: Handle) -> i32;
    }

    /// A WinHTTP handle that closes itself.
    pub struct Owned(pub Handle);

    impl Drop for Owned {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: the handle came from a WinHTTP call and is closed once.
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    /// A null-terminated UTF-16 copy of `text`.
    pub fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }
}

/// Fetch `https://<host><path>`, following redirects, and return the final
/// status and body.
///
/// `path` must begin with `/` and may carry a query string. `headers` are added
/// verbatim; a `User-Agent` is required by the services this is used with.
#[cfg(windows)]
pub fn get(host: &str, path: &str, headers: &[(&str, &str)], limit: usize) -> Result<Response> {
    let mut host = host.to_owned();
    let mut path = path.to_owned();
    for _ in 0..=MAX_REDIRECTS {
        let response = get_once(&host, &path, headers, limit)?;
        if !response.is_redirect() {
            return Ok(response);
        }
        let Some(location) = response.location.clone() else {
            return Ok(response);
        };
        let (next_host, next_path) = split_location(&location)?;
        host = next_host;
        path = next_path;
    }
    bail!("more than {MAX_REDIRECTS} redirects")
}

/// One request, no redirect handling.
#[cfg(windows)]
fn get_once(host: &str, path: &str, headers: &[(&str, &str)], limit: usize) -> Result<Response> {
    use bindings::*;

    if !path.starts_with('/') {
        bail!("an HTTP path must begin with '/', not {path:?}");
    }
    let last_error = |what: &str| -> anyhow::Error {
        let error = io::Error::last_os_error();
        anyhow!("{what} failed: {error}")
    };

    let agent = wide("Eternal");
    // SAFETY: every pointer names a live, null-terminated buffer, and each
    // handle is owned by an `Owned` that closes it exactly once.
    let session = Owned(unsafe {
        WinHttpOpen(
            agent.as_ptr(),
            ACCESS_TYPE_DEFAULT_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        )
    });
    if session.0.is_null() {
        return Err(last_error("opening an HTTP session"));
    }
    unsafe {
        // Resolve, connect, send, receive - in milliseconds. A hung request
        // must not hang the caller's worker for ever.
        WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
    }

    let server = wide(host);
    let connect = Owned(unsafe { WinHttpConnect(session.0, server.as_ptr(), 443, 0) });
    if connect.0.is_null() {
        return Err(last_error("connecting"));
    }

    let verb = wide("GET");
    let object = wide(path);
    let request = Owned(unsafe {
        WinHttpOpenRequest(
            connect.0,
            verb.as_ptr(),
            object.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            FLAG_SECURE,
        )
    });
    if request.0.is_null() {
        return Err(last_error("opening a request"));
    }

    let header_text = headers
        .iter()
        .map(|(name, value)| format!("{name}: {value}\r\n"))
        .collect::<String>();
    let header_wide: Vec<u16> = header_text.encode_utf16().collect();
    let sent = unsafe {
        WinHttpSendRequest(
            request.0,
            if header_wide.is_empty() {
                ptr::null()
            } else {
                header_wide.as_ptr()
            },
            header_wide.len() as u32,
            ptr::null_mut(),
            0,
            0,
            0,
        )
    };
    if sent == 0 {
        return Err(last_error("sending the request"));
    }
    if unsafe { WinHttpReceiveResponse(request.0, ptr::null_mut()) } == 0 {
        return Err(last_error("receiving the response"));
    }

    let mut status: u32 = 0;
    let mut status_len = std::mem::size_of::<u32>() as u32;
    let queried = unsafe {
        WinHttpQueryHeaders(
            request.0,
            QUERY_STATUS_CODE | QUERY_FLAG_NUMBER,
            ptr::null(),
            (&mut status as *mut u32).cast(),
            &mut status_len,
            ptr::null_mut(),
        )
    };
    if queried == 0 {
        return Err(last_error("reading the status"));
    }

    let location = query_text(request.0, QUERY_LOCATION);

    let mut body = Vec::new();
    let mut buffer = vec![0u8; 16 * 1024];
    loop {
        let mut read: u32 = 0;
        let ok = unsafe {
            WinHttpReadData(
                request.0,
                buffer.as_mut_ptr().cast(),
                buffer.len() as u32,
                &mut read,
            )
        };
        if ok == 0 {
            return Err(last_error("reading the response"));
        }
        if read == 0 {
            break;
        }
        if body.len() + read as usize > limit {
            bail!("the response is larger than the {limit} byte limit; it was not kept");
        }
        body.extend_from_slice(&buffer[..read as usize]);
    }

    Ok(Response {
        status: u16::try_from(status).context("a status code wider than 16 bits")?,
        body,
        location,
    })
}

/// Read one string header, or nothing when the server did not send it.
#[cfg(windows)]
fn query_text(request: bindings::Handle, header: u32) -> Option<String> {
    use bindings::*;

    let mut len: u32 = 0;
    // SAFETY: a null buffer asks for the size only, which is the documented
    // way to query a string header.
    unsafe {
        WinHttpQueryHeaders(
            request,
            header,
            ptr::null(),
            ptr::null_mut(),
            &mut len,
            ptr::null_mut(),
        );
    }
    if len == 0 {
        return None;
    }
    let mut buffer = vec![0u16; (len as usize / 2) + 1];
    let ok = unsafe {
        WinHttpQueryHeaders(
            request,
            header,
            ptr::null(),
            buffer.as_mut_ptr().cast(),
            &mut len,
            ptr::null_mut(),
        )
    };
    if ok == 0 {
        return None;
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..end]))
}

/// Split an absolute `https://host/path` into what `get_once` needs.
///
/// Only https is accepted: following a redirect into plaintext would silently
/// drop the transport's protection.
#[cfg(windows)]
fn split_location(location: &str) -> Result<(String, String)> {
    let rest = location
        .strip_prefix("https://")
        .ok_or_else(|| anyhow!("refusing a redirect to {location}"))?;
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, "/"),
    };
    if host.is_empty() {
        bail!("a redirect carried no host");
    }
    Ok((host.to_owned(), path.to_owned()))
}

#[cfg(not(windows))]
pub fn get(_host: &str, _path: &str, _headers: &[(&str, &str)], _limit: usize) -> Result<Response> {
    bail!("HTTPS requests are implemented on Windows only")
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// A real request. Skipped unless `ETERNAL_NETWORK_TESTS` is set, because a
    /// test suite that needs the internet fails for reasons that are not about
    /// the code.
    #[test]
    fn a_real_lookup_reaches_musicbrainz() {
        if std::env::var_os("ETERNAL_NETWORK_TESTS").is_none() {
            return;
        }
        let response = get(
            "musicbrainz.org",
            "/ws/2/discid/XolaZ9vqHbAUmAudD78PXmNdVOw-?fmt=json",
            &[(
                "User-Agent",
                "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)",
            )],
            DEFAULT_LIMIT,
        )
        .expect("the request completes");
        assert_eq!(response.status, 200);
        assert!(
            response.body.starts_with(b"{"),
            "the answer is JSON, not an error page"
        );
    }

    /// The archive answers with a redirect to the archive itself, which is the
    /// case this module follows by hand.
    #[test]
    fn a_real_redirect_is_followed_to_the_picture() {
        if std::env::var_os("ETERNAL_NETWORK_TESTS").is_none() {
            return;
        }
        let response = get(
            "coverartarchive.org",
            "/release/2bd5c1f4-1fa9-4d1e-8f5b-2a8b4b4b4b4b/front-500",
            &[(
                "User-Agent",
                "Eternal/0.1.0 (https://github.com/LeakTechnologies/Eternal-Music)",
            )],
            8 * 1024 * 1024,
        )
        .expect("the request completes");
        // A release the archive does not know answers 404; either way the
        // request must come back with a final status rather than a redirect.
        assert!(
            !matches!(response.status, 301 | 302 | 307 | 308),
            "a redirect was not followed: {}",
            response.status
        );
    }

    #[test]
    fn a_path_that_is_not_absolute_is_refused_before_anything_is_sent() {
        let error = get("musicbrainz.org", "ws/2/discid", &[], DEFAULT_LIMIT)
            .expect_err("a relative path is refused");
        assert!(format!("{error}").contains("must begin with '/'"));
    }

    #[test]
    fn only_https_redirects_are_followed() {
        assert!(split_location("http://example.com/x").is_err());
        assert_eq!(
            split_location("https://archive.org/download/x").unwrap(),
            ("archive.org".to_owned(), "/download/x".to_owned())
        );
        assert_eq!(
            split_location("https://archive.org").unwrap(),
            ("archive.org".to_owned(), "/".to_owned())
        );
    }
}
