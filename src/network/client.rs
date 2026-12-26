use super::{NetworkError, Response, validate};
use std::io::Read;
use std::time::{Duration, Instant};
use url::Url;

const MIB: usize = 1024 * 1024;
const MAX_REDIRECTS: usize = 5;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(5);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);

pub(crate) struct PageNetwork {
    agent: ureq::Agent,
    deadline: Instant,
    remaining_bytes: usize,
    #[cfg(feature = "html")]
    remaining_resources: usize,
}

impl PageNetwork {
    pub fn new() -> Self {
        let config = ureq::Agent::config_builder()
            .max_redirects(0)
            .http_status_as_error(false)
            .accept_encoding("identity")
            .proxy(None)
            .timeout_connect(Some(CONNECT_TIMEOUT))
            .build();
        Self {
            agent: config.into(),
            deadline: Instant::now() + Duration::from_secs(30),
            remaining_bytes: 64 * MIB,
            #[cfg(feature = "html")]
            remaining_resources: 128,
        }
    }

    pub fn document(&mut self, url: &str) -> Result<Response, NetworkError> {
        let url = Url::parse(url).map_err(|_| NetworkError::new("Invalid URL"))?;
        self.fetch(url, 8 * MIB)
    }

    #[cfg(feature = "html")]
    pub fn resource(&mut self, url: Url) -> Result<Response, NetworkError> {
        if self.remaining_resources == 0 {
            return Err(NetworkError::new("Page resource count exceeded"));
        }
        self.remaining_resources -= 1;
        self.fetch(url, 16 * MIB)
    }

    fn fetch(&mut self, mut url: Url, max_bytes: usize) -> Result<Response, NetworkError> {
        let deadline = self.deadline.min(Instant::now() + REQUEST_TIMEOUT);
        for redirects in 0..=MAX_REDIRECTS {
            validate(&url)?;
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(NetworkError::new("Network deadline exceeded"));
            }
            if self.remaining_bytes == 0 {
                return Err(NetworkError::new("Page download budget exhausted"));
            }
            let mut request_url = url.clone();
            request_url.set_fragment(None);
            let mut response = self.agent.get(request_url.as_str())
                .config()
                .timeout_global(Some(remaining))
                .build()
                .call()
                .map_err(|error| NetworkError::new(error.to_string()))?;
            let status = response.status();
            if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308) {
                if redirects == MAX_REDIRECTS {
                    return Err(NetworkError::new("Too many redirects"));
                }
                let location = response.headers().get("location")
                    .and_then(|value| value.to_str().ok())
                    .ok_or_else(|| NetworkError::new("Redirect has no valid Location"))?;
                url = url.join(location).map_err(|_| NetworkError::new("Invalid redirect URL"))?;
                continue;
            }
            if !status.is_success() {
                return Err(NetworkError { code: i32::from(status.as_u16()), message: format!("HTTP {status}") });
            }
            for value in response.headers().get_all("content-encoding") {
                if !value.to_str().is_ok_and(|value| value.trim().eq_ignore_ascii_case("identity")) {
                    return Err(NetworkError::new("Unsupported HTTP Content-Encoding"));
                }
            }
            let limit = max_bytes.min(self.remaining_bytes);
            let mut body = Vec::new();
            let result = response.body_mut().as_reader().take(limit as u64 + 1).read_to_end(&mut body);
            // Charge bytes even when the body is partial or exceeds its limit.
            self.remaining_bytes = self.remaining_bytes.saturating_sub(body.len());
            result.map_err(|error| NetworkError::new(error.to_string()))?;
            if body.len() > limit {
                return Err(NetworkError::new("Response body exceeds download limit"));
            }
            return Ok(Response { final_url: url, body });
        }
        unreachable!()
    }
}
