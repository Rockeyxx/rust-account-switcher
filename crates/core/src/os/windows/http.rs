//! Web requests with Windows' own WinHTTP.
//!
//! Only https, and only to the servers that the caller names, also after a redirect. So the app
//! follows redirects itself. A certificate that Windows does not trust is accepted only from a
//! program on this PC.

use std::ffi::c_void;
use std::io;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use ::windows::Win32::Networking::NetworkListManager::{INetworkListManager, NetworkListManager};
use ::windows::Win32::Networking::WinHttp::{
    SECURITY_FLAG_IGNORE_CERT_CN_INVALID, SECURITY_FLAG_IGNORE_CERT_DATE_INVALID,
    SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE, SECURITY_FLAG_IGNORE_UNKNOWN_CA,
    WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ACCESS_TYPE_NO_PROXY,
    WINHTTP_DISABLE_AUTHENTICATION, WINHTTP_DISABLE_COOKIES, WINHTTP_DISABLE_REDIRECTS,
    WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DISABLE_FEATURE,
    WINHTTP_OPTION_SECURITY_FLAGS, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_LOCATION,
    WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use ::windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use ::windows::core::{PCWSTR, w};
use base64::Engine;

use super::launch::Com;
use super::{Wide, Windows, failed};
use crate::error::{Error, Result};
use crate::os::{Network, Request};

const REDIRECTS: usize = 5;
/// The Riot Client answers with a few hundred bytes.
const LOCAL_BYTES: u64 = 5 * 1024 * 1024;

impl Network for Windows {
    fn is_online(&self) -> bool {
        // If Windows does not say, a request will show it.
        ask_windows().unwrap_or(true)
    }

    fn get(&self, request: &Request<'_>) -> Result<Vec<u8>> {
        let hosts: Vec<String> = request.hosts.iter().map(|host| (*host).into()).collect();
        let address = Address::parse(request.url)?;
        let (max_bytes, end) = (request.max_bytes, Instant::now() + request.max_time);
        within(request.max_time, move || {
            follow(address, &hosts, max_bytes, end)
        })
    }

    fn get_local(
        &self,
        port: u16,
        path: &str,
        user: &str,
        password: &str,
        max_time: Duration,
    ) -> Result<Vec<u8>> {
        let login = base64::engine::general_purpose::STANDARD.encode(format!("{user}:{password}"));
        let header = format!("Authorization: Basic {login}\r\n");
        let address = Address {
            secure: true,
            host: "127.0.0.1".into(),
            port,
            path: path.into(),
        };
        let end = Instant::now() + max_time;
        within(max_time, move || {
            match ask(&address, Trust::ThisPc, &header, LOCAL_BYTES, end)? {
                Answer::Body(body) => Ok(body),
                Answer::Redirect(_) => Err(Error::unexpected("a redirect on this PC")),
            }
        })
    }
}

fn ask_windows() -> Result<bool> {
    let _com = Com::new()?;
    // SAFETY: `Com` is on in this thread, and the object is counted by its own type.
    let online = unsafe {
        let networks: ::windows::core::Result<INetworkListManager> =
            CoCreateInstance(&NetworkListManager, None, CLSCTX_ALL);
        networks.and_then(|networks| networks.IsConnectedToInternet())
    };
    Ok(online.map_err(failed("ask for the network"))?.as_bool())
}

/// WinHTTP has a limit for each step of a request, but none for all of them together. If the time
/// is over, the thread is left alone. It ends by its own limits, and nobody waits for its answer.
fn within<T: Send + 'static>(
    time: Duration,
    ask: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T> {
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || sender.send(ask()));
    receiver
        .recv_timeout(time)
        .unwrap_or_else(|_| Err(too_late()))
}

fn too_late() -> Error {
    Error::System {
        tried: "wait for a server".into(),
        source: io::ErrorKind::TimedOut.into(),
    }
}

fn follow(first: Address, hosts: &[String], max_bytes: u64, end: Instant) -> Result<Vec<u8>> {
    let mut address = first;
    for _ in 0..=REDIRECTS {
        if !address.may_answer(hosts) {
            return Err(Error::unexpected("this server is not allowed"));
        }
        match ask(&address, Trust::Windows, "", max_bytes, end)? {
            Answer::Body(body) => return Ok(body),
            Answer::Redirect(to) => address = address.join(&to)?,
        }
    }
    Err(Error::unexpected("too many redirects"))
}

// Addresses

#[derive(Debug, Clone, PartialEq, Eq)]
struct Address {
    secure: bool,
    host: String,
    port: u16,
    /// With the question behind it.
    path: String,
}

impl Address {
    /// Only what the app needs. Anything unusual, such as a name in front of the server, is refused,
    /// because WinHTTP could understand it in another way than the check of the server.
    fn parse(url: &str) -> Result<Self> {
        let unusual = || Error::unexpected("an address that the app does not open");
        let (secure, rest) = match url.split_once("://") {
            Some((scheme, rest)) if scheme.eq_ignore_ascii_case("https") => (true, rest),
            // Only for tests with a server on the same PC.
            Some(("http", rest)) if cfg!(feature = "demo") => (false, rest),
            _ => return Err(unusual()),
        };
        let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
        let (server, path) = rest.split_at(end);
        let (host, port) = match server.split_once(':') {
            Some((host, port)) => (host, port.parse().map_err(|_| unusual())?),
            None => (server, if secure { 443 } else { 80 }),
        };
        let normal = |c: char| c.is_ascii_alphanumeric() || c == '.' || c == '-';
        if host.is_empty() || !host.chars().all(normal) || (!secure && host != "127.0.0.1") {
            return Err(unusual());
        }
        let path = path.split('#').next().unwrap_or_default();
        if path
            .chars()
            .any(|c| c.is_control() || c == ' ' || c == '\\')
        {
            return Err(unusual());
        }
        Ok(Self {
            secure,
            host: host.to_ascii_lowercase(),
            port,
            path: match path.starts_with('/') {
                true => path.into(),
                false => format!("/{path}"),
            },
        })
    }

    /// Where a redirect leads to: another address, or another path on the same server.
    fn join(&self, to: &str) -> Result<Self> {
        if to.starts_with('/') && !to.starts_with("//") {
            let scheme = if self.secure { "https" } else { "http" };
            return Self::parse(&format!("{scheme}://{}:{}{to}", self.host, self.port));
        }
        let new = Self::parse(to)?;
        if self.secure && !new.secure {
            return Err(Error::unexpected("a redirect to a server without https"));
        }
        Ok(new)
    }

    fn may_answer(&self, hosts: &[String]) -> bool {
        hosts.iter().any(|allowed| {
            let allowed = allowed.to_ascii_lowercase();
            match allowed.strip_prefix('*') {
                Some(end) => self.host.len() > end.len() && self.host.ends_with(end),
                None => self.host == allowed,
            }
        })
    }
}

// One request

/// Whose certificates are good.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Trust {
    Windows,
    /// The Riot Client makes its own certificate. Nothing leaves the PC, and no proxy is used.
    ThisPc,
}

enum Answer {
    Body(Vec<u8>),
    Redirect(String),
}

/// Closes the handle when it is dropped.
struct Web(*mut c_void);

impl Web {
    /// Call it directly after the function that made the handle.
    fn new(handle: *mut c_void, tried: &'static str) -> Result<Self> {
        if handle.is_null() {
            return Err(failed(tried)(::windows::core::Error::from_thread()));
        }
        Ok(Self(handle))
    }

    fn set(&self, option: u32, value: u32) -> Result<()> {
        // SAFETY: the handle is open, and both options that are used here take one number.
        unsafe { WinHttpSetOption(Some(self.0), option, Some(&value.to_ne_bytes())) }
            .map_err(failed("WinHttpSetOption"))
    }
}

impl Drop for Web {
    fn drop(&mut self) {
        // SAFETY: the handle was opened for this value, and nobody else closes it.
        let _ = unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn ask(
    address: &Address,
    trust: Trust,
    header: &str,
    max_bytes: u64,
    end: Instant,
) -> Result<Answer> {
    let access = match trust {
        Trust::Windows => WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
        Trust::ThisPc => WINHTTP_ACCESS_TYPE_NO_PROXY,
    };
    let [host, path] = [&address.host, &address.path].map(Wide::new);
    let (host, path) = (host?, path?);
    // The handles are closed in the opposite order, as Windows wants it.
    // SAFETY: all texts live until after the call that gets them. An empty handle is an error.
    let session =
        unsafe { WinHttpOpen(w!("RASwitcher"), access, PCWSTR::null(), PCWSTR::null(), 0) };
    let session = Web::new(session, "WinHttpOpen")?;
    // SAFETY: as above, and the session is open.
    let server = unsafe { WinHttpConnect(session.0, host.ptr(), address.port, 0) };
    let server = Web::new(server, "WinHttpConnect")?;
    let flags = match address.secure {
        true => WINHTTP_FLAG_SECURE,
        false => WINHTTP_OPEN_REQUEST_FLAGS(0),
    };
    // SAFETY: as above, and the connection is open. An empty list of types means any type.
    let request = unsafe {
        WinHttpOpenRequest(
            server.0,
            w!("GET"),
            path.ptr(),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            flags,
        )
    };
    let request = Web::new(request, "WinHttpOpenRequest")?;
    request.set(
        WINHTTP_OPTION_DISABLE_FEATURE,
        WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
    )?;
    if trust == Trust::ThisPc {
        request.set(
            WINHTTP_OPTION_SECURITY_FLAGS,
            SECURITY_FLAG_IGNORE_UNKNOWN_CA
                | SECURITY_FLAG_IGNORE_CERT_CN_INVALID
                | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID
                | SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE,
        )?;
    }
    let left = end.saturating_duration_since(Instant::now()).as_millis();
    // 0 would mean no limit.
    let left = i32::try_from(left).unwrap_or(i32::MAX).max(1);
    // SAFETY: the handle is open.
    unsafe { WinHttpSetTimeouts(request.0, left, left, left, left) }
        .map_err(failed("WinHttpSetTimeouts"))?;

    let header: Vec<u16> = header.encode_utf16().collect();
    let header = (!header.is_empty()).then_some(header.as_slice());
    // SAFETY: the header lives until after the call, and there is no other data to send.
    unsafe { WinHttpSendRequest(request.0, header, None, 0, 0, 0) }
        .map_err(failed("WinHttpSendRequest"))?;
    // SAFETY: the request was sent.
    unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) }
        .map_err(failed("WinHttpReceiveResponse"))?;
    match status(&request)? {
        200 => body(&request, max_bytes, end).map(Answer::Body),
        301 | 302 | 303 | 307 | 308 => location(&request).map(Answer::Redirect),
        code => Err(Error::unexpected(format!(
            "the server answered with {code}"
        ))),
    }
}

fn status(request: &Web) -> Result<u32> {
    let mut code = 0_u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: with this flag, the function writes one number, and is told its size.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut code).cast()),
            &mut size,
            std::ptr::null_mut(),
        )
    }
    .map_err(failed("WinHttpQueryHeaders"))?;
    Ok(code)
}

fn location(request: &Web) -> Result<String> {
    // Longer addresses are refused.
    let mut text = vec![0_u16; 8192];
    let mut size = (text.len() * 2) as u32;
    // SAFETY: the function writes at most as many bytes as the buffer has.
    unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_LOCATION,
            PCWSTR::null(),
            Some(text.as_mut_ptr().cast()),
            &mut size,
            std::ptr::null_mut(),
        )
    }
    .map_err(failed("WinHttpQueryHeaders"))?;
    String::from_utf16(&text[..size as usize / 2])
        .map_err(|_| Error::unexpected("a redirect that is not valid text"))
}

fn body(request: &Web, max_bytes: u64, end: Instant) -> Result<Vec<u8>> {
    let mut body = Vec::new();
    let mut part = vec![0_u8; 64 * 1024];
    loop {
        let mut read = 0;
        // SAFETY: the function writes at most as many bytes as the buffer has.
        unsafe {
            WinHttpReadData(
                request.0,
                part.as_mut_ptr().cast(),
                part.len() as u32,
                &mut read,
            )
        }
        .map_err(failed("WinHttpReadData"))?;
        if read == 0 {
            return Ok(body);
        }
        body.extend(&part[..read as usize]);
        if body.len() as u64 > max_bytes {
            return Err(Error::unexpected("the answer is too long"));
        }
        if Instant::now() >= end {
            return Err(too_late());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(url: &str) -> Address {
        Address::parse(url).unwrap()
    }

    #[test]
    fn windows_says_whether_the_pc_is_online() {
        ask_windows().unwrap();
    }

    #[test]
    fn an_address_has_a_server_a_port_and_a_path() {
        let parsed = address("https://Example.com/a/b?c=d#e");
        assert_eq!(
            parsed,
            Address {
                secure: true,
                host: "example.com".into(),
                port: 443,
                path: "/a/b?c=d".into(),
            }
        );
        assert_eq!(address("https://example.com:8443").port, 8443);
        assert_eq!(address("https://example.com?x").path, "/?x");
    }

    #[test]
    fn unusual_addresses_are_refused() {
        for url in [
            "http://example.com/",
            "example.com",
            "ftp://example.com/",
            "https:///path",
            "https://example.com@evil.example/",
            "https://example.com:443@evil.example/",
            "https://evil.example\\.example.com/",
            "https://example.com/a b",
            "https://example.com/a\r\nHost: evil.example",
            "https://[::1]/",
            "https://exämple.com/",
        ] {
            assert!(Address::parse(url).is_err(), "{url}");
        }
    }

    #[test]
    fn only_the_named_servers_may_answer() {
        let hosts = ["example.com".to_owned(), "*.cdn.example".to_owned()];
        for (url, allowed) in [
            ("https://example.com/", true),
            ("https://EXAMPLE.com/", true),
            ("https://a.cdn.example/", true),
            ("https://a.b.cdn.example/", true),
            ("https://cdn.example/", false),
            ("https://evilcdn.example/", false),
            ("https://www.example.com/", false),
            ("https://example.com.evil.example/", false),
        ] {
            assert_eq!(address(url).may_answer(&hosts), allowed, "{url}");
        }
    }

    #[test]
    fn a_redirect_stays_on_the_server_or_names_a_new_one() {
        let from = address("https://example.com:8443/a");
        assert_eq!(
            from.join("/b").unwrap(),
            address("https://example.com:8443/b")
        );
        assert_eq!(from.join("https://b.example/").unwrap().host, "b.example");
        for to in ["//evil.example/", "http://127.0.0.1/", "b", ""] {
            assert!(from.join(to).is_err(), "{to}");
        }
    }
}
