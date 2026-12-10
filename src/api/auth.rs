//! Password protection for everyone but this machine.
//!
//! Set `RW_REMOTE_PASSWORD` to require HTTP Basic auth (any user name) for
//! requests that don't come straight from localhost, including those arriving
//! through a tunnel. Without it the dashboard is open to whoever can reach it.

use crate::api::rest::is_local_request;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::net::SocketAddr;
use std::sync::Arc;

const COOKIE: &str = "rw_session";

pub struct Auth {
    password: String,
    /// Handed out as a cookie after a successful login, because not every
    /// browser repeats Basic credentials on the WebSocket handshake. Changes
    /// on restart.
    session: String,
}

impl Auth {
    pub fn from_env() -> Option<Arc<Self>> {
        let password = std::env::var("RW_REMOTE_PASSWORD").ok()?;
        if password.is_empty() {
            return None;
        }
        // RandomState is seeded from the OS random source.
        let random = || RandomState::new().build_hasher().finish();
        Some(Arc::new(Self {
            password,
            session: format!("{:016x}{:016x}", random(), random()),
        }))
    }
}

/// Compares without returning early, so timing doesn't reveal a prefix match.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn base64_decode(text: &str) -> Option<Vec<u8>> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Vec::new();
    let (mut buffer, mut bits) = (0u32, 0);
    for byte in text.trim_end_matches('=').bytes() {
        let value = ALPHABET.iter().position(|&c| c == byte)? as u32;
        buffer = (buffer << 6) | value;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
        }
    }
    Some(out)
}

fn password_matches(header: &str, password: &str) -> bool {
    header
        .strip_prefix("Basic ")
        .and_then(base64_decode)
        .and_then(|bytes| {
            let colon = bytes.iter().position(|&b| b == b':')?;
            Some(same(&bytes[colon + 1..], password.as_bytes()))
        })
        .unwrap_or(false)
}

pub async fn require_auth(
    State(auth): State<Arc<Auth>>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let headers = request.headers();
    if is_local_request(peer, headers) {
        return next.run(request).await;
    }

    let has_session = headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .any(|(name, value)| name == COOKIE && same(value.as_bytes(), auth.session.as_bytes()));
    if has_session {
        return next.run(request).await;
    }

    let logged_in = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| password_matches(v, &auth.password));
    if !logged_in {
        return (
            StatusCode::UNAUTHORIZED,
            [(header::WWW_AUTHENTICATE, "Basic realm=\"ResourceWatch\"")],
            "password required",
        )
            .into_response();
    }

    let mut response = next.run(request).await;
    let cookie = format!(
        "{COOKIE}={}; Path=/; HttpOnly; SameSite=Strict; Max-Age=2592000",
        auth.session
    );
    if let Ok(value) = HeaderValue::from_str(&cookie) {
        response.headers_mut().append(header::SET_COOKIE, value);
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_basic_credentials() {
        // "me:s3cret"
        assert!(password_matches("Basic bWU6czNjcmV0", "s3cret"));
        assert!(!password_matches("Basic bWU6czNjcmV0", "s3cre"));
        assert!(!password_matches("Basic !!!", "s3cret"));
        assert!(!password_matches("Bearer bWU6czNjcmV0", "s3cret"));
    }
}
