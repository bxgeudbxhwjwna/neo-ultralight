//! Optional, blocking HTTP(S) transport. No public ABI depends on the client.
mod client;
#[cfg(feature = "html")]
pub(crate) mod resource;
#[cfg(all(test, feature = "http"))]
mod tests;

pub(crate) use client::PageNetwork;
use url::Url;

pub(crate) fn is_web_url(s: &str) -> bool {
    Url::parse(s).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
}

pub(crate) fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(bytes)).into_owned()
}

#[derive(Debug)]
pub(crate) struct NetworkError {
    pub code: i32,
    pub message: String,
}

impl NetworkError {
    pub fn new(message: impl Into<String>) -> Self {
        Self { code: -1, message: message.into() }
    }
}

pub(crate) struct Response {
    pub final_url: Url,
    pub body: Vec<u8>,
}

fn validate(url: &Url) -> Result<(), NetworkError> {
    let enabled = match url.scheme() {
        "http" => cfg!(feature = "http"),
        "https" => cfg!(feature = "https"),
        _ => false,
    };
    if !enabled {
        return Err(NetworkError::new(format!("URL scheme '{}' is not enabled", url.scheme())));
    }
    if !url.has_host() || !url.username().is_empty() || url.password().is_some() {
        return Err(NetworkError::new("URL must have a host and no embedded credentials"));
    }
    Ok(())
}

#[cfg(all(test, feature = "https", not(feature = "http")))]
#[test]
fn https_only_rejects_plain_http_before_connecting() {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
    listener.set_nonblocking(true).unwrap();
    let url = format!("http://{}/index.html", listener.local_addr().unwrap());
    let error = PageNetwork::new().document(&url).err().unwrap();
    assert!(error.message.contains("scheme 'http'"));
    assert_eq!(listener.accept().unwrap_err().kind(), std::io::ErrorKind::WouldBlock);
}
