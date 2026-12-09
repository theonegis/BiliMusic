use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use reqwest::header::{HeaderMap, HeaderValue, SET_COOKIE};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::CoreError;
use crate::remote_library::{LibrarySession, account_changed};

pub(crate) const QR_TTL: Duration = Duration::from_secs(180);
const POLL_INTERVAL: Duration = Duration::from_millis(1500);
const PROFILE_TTL: Duration = Duration::from_secs(300);
const COOKIE_NAMES: [&str; 4] = ["SESSDATA", "DedeUserID", "DedeUserID__ckMd5", "bili_jct"];

/// Device-native storage for opaque Bilibili credentials. The value is never
/// written into the music library or included in a UI command response.
pub trait AccountStore: Send + Sync {
    fn load(&self) -> Result<Option<String>, CoreError>;
    fn store(&self, value: Option<&str>) -> Result<(), CoreError>;

    fn load_legacy(&self, _allow_interaction: bool) -> Result<Option<String>, CoreError> {
        Ok(None)
    }
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Account {
    pub uid: u64,
    pub name: String,
}

#[derive(Clone, Deserialize, Serialize)]
pub(crate) struct Cookies(BTreeMap<String, String>);

fn cookie_octets(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 2048
        && value.bytes().all(
            |byte| matches!(byte, 0x21 | 0x23..=0x2b | 0x2d..=0x3a | 0x3c..=0x5b | 0x5d..=0x7e),
        )
}

impl Cookies {
    pub fn read(headers: &HeaderMap) -> Result<Self, CoreError> {
        let values = headers
            .get_all(SET_COOKIE)
            .iter()
            .filter_map(|header| header.to_str().ok())
            .filter_map(|line| line.split(';').next()?.split_once('='))
            .map(|(name, value)| (name.trim(), value.trim()))
            .filter(|(name, value)| COOKIE_NAMES.contains(name) && cookie_octets(value))
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .collect();
        let cookies = Self(values);
        cookies
            .valid()
            .then_some(cookies)
            .ok_or(CoreError::Permission("哔哩哔哩未能完成登录，请重新扫码"))
    }

    fn valid(&self) -> bool {
        self.0.contains_key("SESSDATA")
            && self
                .0
                .iter()
                .all(|(name, value)| COOKIE_NAMES.contains(&name.as_str()) && cookie_octets(value))
    }

    pub fn header(&self) -> HeaderValue {
        let value = self
            .0
            .iter()
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        let mut header = HeaderValue::from_str(&value).expect("validated cookie octets");
        header.set_sensitive(true);
        header
    }

    pub fn csrf(&self) -> Option<&str> {
        self.0.get("bili_jct").map(String::as_str)
    }

    pub fn matches_account(&self, uid: u64) -> bool {
        self.0
            .get("DedeUserID")
            .is_none_or(|id| id.parse() == Ok(uid))
    }
}

#[derive(Deserialize, Serialize)]
struct Credential {
    account: Account,
    cookies: Cookies,
}

impl Credential {
    fn decode(value: &str) -> Result<Self, CoreError> {
        let invalid = CoreError::Permission("保存的登录已失效，请重新扫码");
        if value.len() > 10_000 {
            return Err(invalid);
        }
        let decoded: Self = serde_json::from_str(value)
            .map_err(|_| CoreError::Permission("保存的登录已失效，请重新扫码"))?;
        if decoded.account.uid == 0
            || decoded.account.name.trim().is_empty()
            || decoded.account.name.chars().count() > 80
            || !decoded.cookies.valid()
            || !decoded.cookies.matches_account(decoded.account.uid)
        {
            return Err(invalid);
        }
        Ok(decoded)
    }
}

struct Attempt {
    key: String,
    started: Instant,
    phase: &'static str,
    last_poll: Option<Instant>,
    busy: bool,
    cookies: Option<Cookies>,
}

pub(crate) enum Poll {
    Outcome(Value),
    Remote {
        key: String,
        cookies: Option<Cookies>,
    },
}

#[derive(Default)]
struct State {
    serial: u64,
    attempt: Option<Attempt>,
    loaded: bool,
    session: Option<Credential>,
    revision: u64,
    checked_at: Option<Instant>,
    expired: bool,
    stored: bool,
    persistent: bool,
}

impl State {
    fn replace(&mut self, credential: Option<Credential>) {
        self.session = credential;
        self.revision = self.revision.wrapping_add(1);
        self.checked_at = None;
        self.expired = false;
        self.persistent = false;
    }

    fn use_saved(&mut self, credential: Credential) {
        self.replace(Some(credential));
        self.stored = true;
        self.persistent = true;
    }

    fn status(&self) -> Value {
        if let Some(session) = &self.session {
            json!({"status":"logged_in","account":&session.account,"persistent":self.persistent})
        } else if self.expired {
            phase("expired")
        } else {
            phase("guest")
        }
    }

    fn is_attempt(&self, id: &str) -> bool {
        id.parse::<u64>() == Ok(self.serial)
    }
}

pub(crate) fn phase(status: &str) -> Value {
    json!({"status":status})
}

pub(crate) struct Auth {
    state: Mutex<State>,
    vault: Option<Arc<dyn AccountStore>>,
}

impl Auth {
    pub fn new(vault: Option<Arc<dyn AccountStore>>) -> Self {
        Self {
            state: Mutex::new(State::default()),
            vault,
        }
    }

    fn state(&self) -> Result<MutexGuard<'_, State>, CoreError> {
        let mut state = self.state.lock().map_err(|_| CoreError::SecureStorage)?;
        if !state.loaded {
            state.loaded = true;
            if let Some(vault) = &self.vault {
                match vault.load() {
                    Ok(Some(value)) => {
                        state.stored = true;
                        if let Ok(credential) = Credential::decode(&value) {
                            state.use_saved(credential);
                        }
                    }
                    Ok(None) => {
                        if let Ok(Some(value)) = vault.load_legacy(false)
                            && let Ok(credential) = Credential::decode(&value)
                            && vault.store(Some(&value)).is_ok()
                        {
                            state.use_saved(credential);
                        }
                    }
                    Err(_) => {}
                }
            }
        }
        Ok(state)
    }

    pub fn try_legacy_login(&self) -> Result<(), CoreError> {
        let state = self.state()?;
        if state.session.is_some() || state.stored || state.expired {
            return Ok(());
        }
        let revision = state.revision;
        let serial = state.serial;
        drop(state);

        let Some(vault) = &self.vault else {
            return Ok(());
        };
        let Some(value) = vault.load_legacy(true)? else {
            return Ok(());
        };
        let credential = Credential::decode(&value)?;
        let mut state = self.state()?;
        if state.revision != revision || state.serial != serial {
            return Err(account_changed());
        }
        vault.store(Some(&value))?;
        state.use_saved(credential);
        Ok(())
    }

    pub fn reserve(&self) -> Result<String, CoreError> {
        let mut state = self.state()?;
        state.serial = state.serial.wrapping_add(1);
        state.attempt = None;
        Ok(state.serial.to_string())
    }

    pub fn start(&self, id: &str, key: String) -> Result<(), CoreError> {
        let mut state = self.state()?;
        if !state.is_attempt(id) {
            return Err(CoreError::Invalid("扫码请求已取消"));
        }
        state.attempt = Some(Attempt {
            key,
            started: Instant::now(),
            phase: "waiting",
            last_poll: None,
            busy: false,
            cookies: None,
        });
        Ok(())
    }

    pub fn cancel(&self, id: &str) -> Result<Value, CoreError> {
        let mut state = self.state()?;
        if state.is_attempt(id) {
            state.attempt = None;
            state.serial = state.serial.wrapping_add(1);
        }
        Ok(Value::Null)
    }

    pub fn begin_poll(&self, id: &str) -> Result<Poll, CoreError> {
        let mut state = self.state()?;
        if !state.is_attempt(id) {
            return Ok(Poll::Outcome(phase("cancelled")));
        }
        let Some(attempt) = &mut state.attempt else {
            return Ok(Poll::Outcome(phase("cancelled")));
        };
        if attempt.started.elapsed() >= QR_TTL {
            state.attempt = None;
            return Ok(Poll::Outcome(phase("expired")));
        }
        if attempt.busy
            || attempt
                .last_poll
                .is_some_and(|last| last.elapsed() < POLL_INTERVAL)
        {
            return Ok(Poll::Outcome(phase(attempt.phase)));
        }
        attempt.busy = true;
        attempt.last_poll = Some(Instant::now());
        Ok(Poll::Remote {
            key: attempt.key.clone(),
            cookies: attempt.cookies.clone(),
        })
    }

    pub fn phase(&self, id: &str, result: &'static str) -> Result<Value, CoreError> {
        let mut state = self.state()?;
        if !state.is_attempt(id) {
            return Ok(phase("cancelled"));
        }
        let Some(attempt) = &mut state.attempt else {
            return Ok(phase("cancelled"));
        };
        if result == "expired" || attempt.started.elapsed() >= QR_TTL {
            state.attempt = None;
            return Ok(phase("expired"));
        }
        attempt.busy = false;
        if result == "scanned" {
            attempt.phase = result;
        }
        Ok(phase(attempt.phase))
    }

    pub fn approved(&self, id: &str, cookies: &Cookies) -> Result<bool, CoreError> {
        let mut state = self.state()?;
        if !state.is_attempt(id) {
            return Ok(false);
        }
        let Some(attempt) = &mut state.attempt else {
            return Ok(false);
        };
        attempt.phase = "scanned";
        attempt.cookies = Some(cookies.clone());
        Ok(true)
    }

    pub fn complete(
        &self,
        id: &str,
        account: Account,
        cookies: Cookies,
    ) -> Result<Value, CoreError> {
        let mut state = self.state()?;
        if !state.is_attempt(id) || state.attempt.is_none() {
            return Ok(phase("cancelled"));
        }
        state.attempt = None;
        let credential = Credential { account, cookies };
        let persisted = if let Some(vault) = &self.vault {
            let value = serde_json::to_string(&credential)?;
            vault.store(Some(&value)).is_ok()
        } else {
            false
        };
        state.replace(Some(credential));
        state.stored |= persisted;
        state.persistent = persisted;
        state.checked_at = Some(Instant::now());
        Ok(state.status())
    }

    pub fn status(&self) -> Result<Value, CoreError> {
        Ok(self.state()?.status())
    }

    pub fn credential(&self, refresh_profile: bool) -> Result<Option<(u64, Cookies)>, CoreError> {
        let state = self.state()?;
        if refresh_profile
            && state
                .checked_at
                .is_some_and(|when| when.elapsed() < PROFILE_TTL)
        {
            return Ok(None);
        }
        Ok(state
            .session
            .as_ref()
            .map(|session| (state.revision, session.cookies.clone())))
    }

    pub fn library_session(&self) -> Result<LibrarySession, CoreError> {
        let state = self.state()?;
        let session = state.session.as_ref().ok_or_else(|| {
            CoreError::Account(if state.expired {
                "哔哩哔哩登录已过期，请重新扫码"
            } else {
                "请先登录哔哩哔哩账号"
            })
        })?;
        Ok(LibrarySession {
            uid: session.account.uid,
            revision: state.revision,
            cookies: session.cookies.clone(),
        })
    }

    pub fn with_library_revision<T>(
        &self,
        revision: u64,
        run: impl FnOnce() -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        let state = self.state()?;
        if state.session.is_some() && state.revision == revision {
            run()
        } else {
            Err(account_changed())
        }
    }

    pub fn profile(&self, revision: u64, account: Account) -> Result<Value, CoreError> {
        let mut state = self.state()?;
        if state.revision == revision
            && let Some(credential) = &mut state.session
        {
            credential.account = account;
            state.checked_at = Some(Instant::now());
        }
        Ok(state.status())
    }

    pub fn expire(&self, revision: u64) -> Result<(), CoreError> {
        let mut state = self.state()?;
        if state.revision == revision && state.session.is_some() {
            if state.stored
                && let Some(vault) = &self.vault
                && vault.store(None).is_ok()
            {
                state.stored = false;
            }
            state.replace(None);
            state.expired = true;
        }
        Ok(())
    }

    pub fn logout(&self) -> Result<Option<Cookies>, CoreError> {
        let mut state = self.state()?;
        state.attempt = None;
        state.serial = state.serial.wrapping_add(1);
        if state.stored
            && let Some(vault) = &self.vault
        {
            vault.store(None)?;
            state.stored = false;
        }
        let cookies = state.session.take().map(|session| session.cookies);
        state.replace(None);
        Ok(cookies)
    }

    pub fn restore(&self, value: &str) -> Result<(), CoreError> {
        let credential = (!value.is_empty())
            .then(|| Credential::decode(value))
            .transpose()?;
        let mut state = self.state()?;
        state.replace(credential);
        Ok(())
    }

    pub fn export(&self) -> Result<Option<String>, CoreError> {
        self.state()?
            .session
            .as_ref()
            .map(serde_json::to_string)
            .transpose()
            .map_err(Into::into)
    }
}

#[cfg(target_os = "ios")]
pub(crate) struct IosKeychain;

#[cfg(target_os = "ios")]
impl AccountStore for IosKeychain {
    fn load(&self) -> Result<Option<String>, CoreError> {
        use security_framework::passwords::get_generic_password;
        match get_generic_password("cn.tzy.bilimusic.bilibili", "session") {
            Ok(value) => String::from_utf8(value)
                .map(Some)
                .map_err(|_| CoreError::SecureStorage),
            Err(error) if error.code() == -25300 => Ok(None),
            Err(_) => Err(CoreError::SecureStorage),
        }
    }

    fn store(&self, value: Option<&str>) -> Result<(), CoreError> {
        use security_framework::passwords::{delete_generic_password, set_generic_password};
        let service = "cn.tzy.bilimusic.bilibili";
        let result = match value {
            Some(value) => set_generic_password(service, "session", value.as_bytes()),
            None => delete_generic_password(service, "session"),
        };
        match result {
            Ok(()) => Ok(()),
            Err(error) if value.is_none() && error.code() == -25300 => Ok(()),
            Err(_) => Err(CoreError::SecureStorage),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Vault(Mutex<Option<String>>);

    impl AccountStore for Vault {
        fn load(&self) -> Result<Option<String>, CoreError> {
            Ok(self.0.lock().unwrap().clone())
        }

        fn store(&self, value: Option<&str>) -> Result<(), CoreError> {
            *self.0.lock().unwrap() = value.map(str::to_owned);
            Ok(())
        }
    }

    fn cookies() -> Cookies {
        let mut headers = HeaderMap::new();
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("SESSDATA=test%2Cvalue==; Secure; HttpOnly"),
        );
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("DedeUserID=42; Secure"),
        );
        headers.append(
            SET_COOKIE,
            HeaderValue::from_static("unrelated=ignored; Secure"),
        );
        Cookies::read(&headers).unwrap()
    }

    #[test]
    fn legacy_login_migrates_silently_when_available_or_at_an_explicit_login() {
        struct LegacyVault {
            current: Vault,
            saved: String,
            requires_interaction: bool,
            attempts: Mutex<Vec<bool>>,
        }

        impl AccountStore for LegacyVault {
            fn load(&self) -> Result<Option<String>, CoreError> {
                self.current.load()
            }

            fn store(&self, value: Option<&str>) -> Result<(), CoreError> {
                self.current.store(value)
            }

            fn load_legacy(&self, allow_interaction: bool) -> Result<Option<String>, CoreError> {
                self.attempts.lock().unwrap().push(allow_interaction);
                Ok((!self.requires_interaction || allow_interaction).then(|| self.saved.clone()))
            }
        }

        for requires_interaction in [false, true] {
            let value = serde_json::to_string(&Credential {
                account: Account {
                    uid: 42,
                    name: "示例用户".into(),
                },
                cookies: cookies(),
            })
            .unwrap();
            let vault = Arc::new(LegacyVault {
                current: Vault::default(),
                saved: value,
                requires_interaction,
                attempts: Mutex::new(Vec::new()),
            });
            let auth = Auth::new(Some(vault.clone()));
            assert_eq!(
                auth.credential(false).unwrap().is_some(),
                !requires_interaction
            );
            assert_eq!(*vault.attempts.lock().unwrap(), [false]);
            if requires_interaction {
                assert_eq!(auth.status().unwrap()["status"], "guest");
                auth.try_legacy_login().unwrap();
            }
            let reopened = Auth::new(Some(vault.clone()));
            assert_eq!(reopened.status().unwrap()["persistent"], true);
            assert_eq!(reopened.status().unwrap()["account"]["uid"], 42);
            let expected = if requires_interaction {
                vec![false, true]
            } else {
                vec![false]
            };
            assert_eq!(*vault.attempts.lock().unwrap(), expected);
        }
    }

    #[test]
    fn approved_session_is_restored_from_vault_and_omitted_from_public_state() {
        let vault = Arc::new(Vault::default());
        let auth = Auth::new(Some(vault.clone()));
        let id = auth.reserve().unwrap();
        auth.start(&id, "test-key".into()).unwrap();
        let header = cookies().header();
        assert!(header.is_sensitive());
        assert_eq!(
            header.to_str().unwrap(),
            "DedeUserID=42; SESSDATA=test%2Cvalue=="
        );
        let account = Account {
            uid: 42,
            name: "示例用户".into(),
        };
        let status = auth.complete(&id, account, cookies()).unwrap();
        assert_eq!(status["status"], "logged_in");
        assert_eq!(status["persistent"], true);
        assert!(!status.to_string().contains("SESSDATA"));

        let reopened = Auth::new(Some(vault.clone()));
        assert_eq!(reopened.status().unwrap()["account"]["uid"], 42);
        assert_eq!(
            reopened.credential(false).unwrap().unwrap().1.header(),
            header
        );
        reopened.logout().unwrap();
        assert!(vault.load().unwrap().is_none());
        assert_eq!(reopened.status().unwrap()["status"], "guest");
    }

    #[test]
    fn replaced_and_cancelled_attempts_cannot_install_a_late_session() {
        let auth = Auth::new(None);
        let first = auth.reserve().unwrap();
        auth.start(&first, "old".into()).unwrap();
        assert!(matches!(
            auth.begin_poll(&first).unwrap(),
            Poll::Remote { .. }
        ));
        let next = auth.reserve().unwrap();
        assert!(!auth.approved(&first, &cookies()).unwrap());
        auth.start(&next, "new".into()).unwrap();
        auth.cancel(&next).unwrap();
        let account = Account {
            uid: 42,
            name: "示例用户".into(),
        };
        assert_eq!(
            auth.complete(&next, account, cookies()).unwrap()["status"],
            "cancelled"
        );
        assert_eq!(auth.status().unwrap()["status"], "guest");
    }

    #[test]
    fn an_expired_attempt_clears_provisional_cookies() {
        let auth = Auth::new(None);
        let id = auth.reserve().unwrap();
        auth.start(&id, "test".into()).unwrap();
        assert!(auth.approved(&id, &cookies()).unwrap());
        auth.state().unwrap().attempt.as_mut().unwrap().started -= QR_TTL;
        assert!(
            matches!(auth.begin_poll(&id).unwrap(), Poll::Outcome(value) if value["status"] == "expired")
        );
        assert!(auth.export().unwrap().is_none());
    }
}
