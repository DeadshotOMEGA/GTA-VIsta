//! GitHub login stays native. Only the short user code and account label reach the webview.
use super::*;
use reqwest::{
    blocking::Client,
    header::{AUTHORIZATION, HeaderValue},
};
use serde::{Deserialize, Serialize};

const VAULT: &str = "GTA VIsta/GitHub/Public API";
#[derive(Serialize, Deserialize)]
struct Secret {
    login: String,
    method: String,
    token: String,
}
#[derive(Deserialize)]
struct Device {
    device_code: String,
    user_code: String,
    expires_in: i64,
    interval: i64,
}
struct Pending {
    client: String,
    code: Device,
    next: i64,
    expires: i64,
}
#[derive(Default)]
pub(super) struct Github {
    account: Mutex<Option<Secret>>,
    pending: Mutex<Option<Pending>>,
    actions: Mutex<()>,
}
#[derive(Serialize, Default)]
pub struct Connection {
    login: Option<String>,
    method: Option<String>,
    user_code: Option<String>,
    wait: i64,
    client_id: Option<&'static str>,
}
fn invalid() -> Error {
    Error::Invalid(
        "GitHub sign-in failed. Check the token or device authorization and try again.".into(),
    )
}
fn storage() -> Error {
    Error::Invalid("Windows Credential Manager is unavailable. Check access and try again.".into())
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn vault(value: Option<Option<&Secret>>) -> Result<Option<Secret>> {
    use windows_sys::Win32::Security::Credentials::*;
    let mut target: Vec<u16> = VAULT.encode_utf16().chain([0]).collect();
    let missing = || std::io::Error::last_os_error().raw_os_error() == Some(1168);
    // SAFETY: target and blob live through each synchronous WinCred call. The read
    // buffer is owned by Windows and released exactly once after deserialization.
    unsafe {
        match value {
            None => {
                let mut raw = std::ptr::null_mut();
                if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) == 0 {
                    return if missing() { Ok(None) } else { Err(storage()) };
                }
                let c = &*raw;
                let result = if c.CredentialBlob.is_null() || c.CredentialBlobSize > 2560 {
                    Err(storage())
                } else {
                    serde_json::from_slice(std::slice::from_raw_parts(
                        c.CredentialBlob,
                        c.CredentialBlobSize as usize,
                    ))
                    .map(Some)
                    .map_err(|_| storage())
                };
                CredFree(raw.cast());
                return result;
            }
            Some(None) => {
                if CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) == 0 && !missing() {
                    return Err(storage());
                }
            }
            Some(Some(secret)) => {
                let mut bytes = serde_json::to_vec(secret).map_err(|_| storage())?;
                let c = CREDENTIALW {
                    Type: CRED_TYPE_GENERIC,
                    TargetName: target.as_mut_ptr(),
                    Persist: CRED_PERSIST_LOCAL_MACHINE,
                    CredentialBlobSize: bytes.len() as u32,
                    CredentialBlob: bytes.as_mut_ptr(),
                    ..Default::default()
                };
                let ok = CredWriteW(&c, 0);
                bytes.fill(0);
                if ok == 0 {
                    return Err(storage());
                }
            }
        }
    }
    Ok(None)
}
#[cfg(not(windows))]
fn vault(_: Option<Option<&Secret>>) -> Result<Option<Secret>> {
    let _ = VAULT;
    Err(storage())
}

pub(super) fn eligible(url: &str) -> bool {
    url.starts_with("https://api.github.com/repos/")
        || url.starts_with("https://api.github.com/search/repositories?")
}
fn header(token: &str) -> Result<HeaderValue> {
    if !(10..=1024).contains(&token.len())
        || !token
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'_')
    {
        return Err(invalid());
    }
    let mut v = HeaderValue::from_str(&format!("Bearer {token}")).map_err(|_| invalid())?;
    v.set_sensitive(true);
    Ok(v)
}
fn post(client: &Client, path: &str, pairs: &[(&str, &str)]) -> Result<serde_json::Value> {
    let mut body = reqwest::Url::parse("https://github.com").unwrap();
    body.query_pairs_mut().extend_pairs(pairs.iter().copied());
    client
        .post(format!("https://github.com/login/{path}"))
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body.query().unwrap_or_default().to_string())
        .send()
        .and_then(|r| r.error_for_status())
        .and_then(|r| r.json())
        .map_err(|_| invalid())
}
impl Net {
    pub(super) fn github_header(&self, url: &str) -> Option<HeaderValue> {
        if !eligible(url) {
            return None;
        }
        self.github
            .account
            .lock()
            .unwrap()
            .as_ref()
            .and_then(|a| header(&a.token).ok())
    }
    pub(super) fn reject_github(&self, sent: &HeaderValue) {
        let mut current = self.github.account.lock().unwrap();
        if current
            .as_ref()
            .and_then(|s| header(&s.token).ok())
            .as_ref()
            == Some(sent)
        {
            let _ = vault(Some(None));
            *current = None;
            self.traffic.github(false, true);
        }
    }
    fn switch(&self, account: Option<Secret>, save: bool) -> Result<()> {
        let mut current = self.github.account.lock().unwrap();
        if save {
            vault(Some(account.as_ref()))?;
        }
        self.traffic.github(account.is_some(), save);
        *current = account;
        Ok(())
    }
    pub(super) fn github_action(&self, action: &str, input: &str) -> Result<Connection> {
        let _guard = self.github.actions.lock().unwrap();
        let mut pending = self.github.pending.lock().unwrap();
        let mut login = None;
        match action {
            "restore" => self.switch(vault(None)?, false)?,
            "status" => {}
            "disconnect" => {
                *pending = None;
                self.switch(None, true)?
            }
            "cancel" => *pending = None,
            "token" => {
                *pending = None;
                login = Some((input.trim().to_owned(), "token"))
            }
            "start" => {
                let id = input.trim();
                if !(10..=32).contains(&id.len()) || !id.bytes().all(|c| c.is_ascii_alphanumeric())
                {
                    return Err(invalid());
                }
                let code: Device = serde_json::from_value(post(
                    &self.auth_client,
                    "device/code",
                    &[("client_id", id)],
                )?)
                .map_err(|_| invalid())?;
                if !(1..=3600).contains(&code.expires_in) || !(1..=120).contains(&code.interval) {
                    return Err(invalid());
                }
                *pending = Some(Pending {
                    client: id.into(),
                    next: now() + code.interval,
                    expires: now() + code.expires_in,
                    code,
                });
            }
            "poll" => {
                let p = pending.as_mut().ok_or_else(invalid)?;
                if now() >= p.expires {
                    *pending = None;
                    return Err(invalid());
                }
                if now() >= p.next {
                    let response = post(
                        &self.auth_client,
                        "oauth/access_token",
                        &[
                            ("client_id", &p.client),
                            ("device_code", &p.code.device_code),
                            ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                        ],
                    )?;
                    match response["error"].as_str() {
                        Some("authorization_pending") => {}
                        Some("slow_down") => p.code.interval += 5,
                        _ => {
                            *pending = None;
                            login = Some((
                                response["access_token"]
                                    .as_str()
                                    .ok_or_else(invalid)?
                                    .to_owned(),
                                "oauth",
                            ))
                        }
                    }
                    if let Some(p) = pending.as_mut() {
                        p.next = now() + p.code.interval;
                    }
                }
            }
            _ => return Err(invalid()),
        }
        if let Some((token, method)) = login {
            let response = self
                .auth_client
                .get("https://api.github.com/user")
                .header(AUTHORIZATION, header(&token)?)
                .send()
                .and_then(|r| r.error_for_status())
                .map_err(|_| invalid())?;
            let headers = response.headers().clone();
            #[derive(Deserialize)]
            struct User {
                login: String,
            }
            let user: User = response.json().map_err(|_| invalid())?;
            self.switch(
                Some(Secret {
                    login: user.login,
                    method: method.into(),
                    token,
                }),
                true,
            )?;
            let _ = self.traffic.observe(
                &Scope::new("https://api.github.com/user"),
                200,
                &headers,
                false,
                now(),
            );
        }
        let a = self.github.account.lock().unwrap();
        Ok(Connection {
            login: a.as_ref().map(|s| s.login.clone()),
            method: a.as_ref().map(|s| s.method.clone()),
            user_code: pending.as_ref().map(|p| p.code.user_code.clone()),
            wait: pending.as_ref().map_or(0, |p| (p.next - now()).max(1)),
            client_id: option_env!("VISTA_GITHUB_CLIENT_ID"),
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn github_only_and_sensitive() {
        assert!(eligible("https://api.github.com/repos/a/b/releases"));
        assert!(eligible(
            "https://api.github.com/search/repositories?q=test"
        ));
        for url in [
            "http://api.github.com/repos/a/b",
            "https://api.github.com.evil/repos/a/b",
            "https://api.github.com@evil/repos/a/b",
            "https://github.com/a/b",
            "https://git.gtahub.st/repos/a/b",
        ] {
            assert!(!eligible(url))
        }
        let h = header("github_pat_fixture").unwrap();
        assert!(h.is_sensitive());
        assert!(!format!("{h:?}").contains("fixture"));
        assert!(header("bad token\r\n").is_err());
    }
}
