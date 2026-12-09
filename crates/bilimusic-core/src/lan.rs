mod transport;

#[cfg(not(any(target_os = "ios", target_os = "android")))]
mod host;

use std::net::Ipv4Addr;
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use rand::Rng as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::lan_library::LanLibrary;
use crate::model::Request;
use crate::{CoreError, Inner, Storage};

use transport::{HELLO_LIMIT, LIBRARY_LIMIT, allowed_address, connect, receive_frame, send_frame};

const CLIENT_KEY: &str = "paired_computer";
const PREFIX: &str = "bilimusic-lan-v1:";
const PROTOCOL_VERSION: u8 = 1;
const PAIRING_REJECTED: &str = "配对码已过期或已用过，请在电脑上生成新的配对码";
const BUSY: CoreError = CoreError::Lan("正在同步，请稍候");
pub(crate) const SHARED_LIBRARY_LIMIT: usize = LIBRARY_LIMIT / 2 - 1024;

#[derive(Default)]
pub(crate) struct Lan {
    client: Mutex<()>,
    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    host: host::HostState,
}

#[derive(Clone, Deserialize, Serialize)]
struct Endpoint {
    address: Ipv4Addr,
    port: u16,
    certificate: String,
}

#[derive(Deserialize, Serialize)]
struct Invitation {
    endpoint: Endpoint,
    ticket: String,
}

#[derive(Deserialize, Serialize)]
struct Computer {
    endpoint: Endpoint,
    device: String,
    secret: String,
    last_sync: u64,
    previous: LanLibrary,
}

#[derive(Deserialize, Serialize)]
struct Hello {
    version: u8,
    #[serde(flatten)]
    access: Access,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
enum Access {
    Pair {
        ticket: String,
        device: String,
        name: String,
        secret: String,
    },
    Sync {
        device: String,
        secret: String,
    },
    Leave {
        device: String,
        secret: String,
    },
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
enum Permit {
    Proceed,
    InvalidInvitation,
    NotPaired,
    Upgrade,
}

#[derive(Deserialize, Serialize)]
struct Exchange {
    library: LanLibrary,
    previous: LanLibrary,
}

#[derive(Deserialize, Serialize)]
#[serde(tag = "result", content = "data", rename_all = "snake_case")]
enum ExchangeReply {
    Library(LanLibrary),
    TooLarge,
}

impl Lan {
    pub(crate) fn dispatch(
        &self,
        engine: &std::sync::Arc<Inner>,
        request: Request,
    ) -> Result<Value, CoreError> {
        match request {
            Request::LanStatus => self.status(engine),
            Request::LanPair { code, name } => self.pair(engine, &code, &name),
            Request::LanSync => self.sync(engine),
            Request::LanForget { device_id: None } => self.forget(engine),
            #[cfg(not(any(target_os = "ios", target_os = "android")))]
            request => {
                self.host.dispatch(engine, request)?;
                self.status(engine)
            }
            #[cfg(any(target_os = "ios", target_os = "android"))]
            _ => Err(CoreError::Invalid("请在电脑上开启局域网同步")),
        }
    }

    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    pub(crate) fn restore(&self, engine: &std::sync::Arc<Inner>) {
        self.host.restore(engine);
    }

    #[cfg(not(any(target_os = "ios", target_os = "android")))]
    pub(crate) fn host_revision(&self) -> u64 {
        self.host.revision()
    }

    fn status(&self, engine: &Inner) -> Result<Value, CoreError> {
        let computer: Option<Computer> = storage(engine)?.lan_get(CLIENT_KEY)?;
        let mut result = json!({ "computer": computer.map(|peer| json!({
            "address": format!("{}:{}", peer.endpoint.address, peer.endpoint.port),
            "last_sync": peer.last_sync,
        })) });
        #[cfg(not(any(target_os = "ios", target_os = "android")))]
        {
            result["host"] = self.host.status(engine)?;
        }
        Ok(result.take())
    }

    fn pair(&self, engine: &Inner, code: &str, name: &str) -> Result<Value, CoreError> {
        let _operation = self.client.try_lock().map_err(|_| BUSY)?;
        let invitation = Invitation::decode(code)?;
        if storage(engine)?.lan_has(CLIENT_KEY)? {
            return Err(CoreError::Lan("请先解除当前电脑的配对"));
        }
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 || name.chars().any(char::is_control) {
            return Err(CoreError::Invalid("设备名称长度应为 1 到 40 个字符"));
        }
        let peer = Computer {
            endpoint: invitation.endpoint,
            device: random_secret(16),
            secret: random_secret(32),
            last_sync: 0,
            previous: LanLibrary::default(),
        };
        let access = Access::Pair {
            ticket: invitation.ticket,
            device: peer.device.clone(),
            name: name.into(),
            secret: peer.secret.clone(),
        };
        self.exchange(engine, peer, access)
    }

    fn sync(&self, engine: &Inner) -> Result<Value, CoreError> {
        let _operation = self.client.try_lock().map_err(|_| BUSY)?;
        let peer: Computer = storage(engine)?
            .lan_get(CLIENT_KEY)?
            .ok_or(CoreError::Lan("请先与电脑配对"))?;
        let access = Access::Sync {
            device: peer.device.clone(),
            secret: peer.secret.clone(),
        };
        self.exchange(engine, peer, access)
    }

    fn forget(&self, engine: &Inner) -> Result<Value, CoreError> {
        let _operation = self.client.try_lock().map_err(|_| BUSY)?;
        let peer: Option<Computer> = storage(engine)?.lan_get(CLIENT_KEY)?;
        if let Some(peer) = peer {
            // Offline local removal is still possible. The owner can revoke this device on the computer.
            let _ = open_channel(
                &peer.endpoint,
                Access::Leave {
                    device: peer.device,
                    secret: peer.secret,
                },
            );
            storage(engine)?.lan_remove(CLIENT_KEY)?;
        }
        self.status(engine)
    }

    fn exchange(
        &self,
        engine: &Inner,
        mut peer: Computer,
        access: Access,
    ) -> Result<Value, CoreError> {
        let local = storage(engine)?.snapshot()?.lan_library();
        if serde_json::to_vec(&local)?.len() > SHARED_LIBRARY_LIMIT {
            return Err(CoreError::LanSize);
        }
        let mut channel = open_channel(&peer.endpoint, access)?;
        let outgoing = Exchange {
            library: local,
            previous: std::mem::take(&mut peer.previous),
        };
        send_frame(&mut channel, &outgoing, LIBRARY_LIMIT)?;
        let mut received = match receive_frame(&mut channel, LIBRARY_LIMIT)? {
            ExchangeReply::Library(library) => library,
            ExchangeReply::TooLarge => return Err(CoreError::LanSize),
        };
        received.validate()?;
        peer.previous = received;
        peer.last_sync = timestamp();
        // Edits made while the network request was in progress stay on the device.
        storage(engine)?.lan_merge(&peer.previous, &outgoing.library, (CLIENT_KEY, &peer), None)?;
        self.status(engine)
    }
}

fn open_channel(
    endpoint: &Endpoint,
    access: Access,
) -> Result<rustls::StreamOwned<rustls::ClientConnection, transport::DeadlineStream>, CoreError> {
    let mut channel = connect(endpoint.address, endpoint.port, endpoint.certificate_der()?)?;
    send_frame(
        &mut channel,
        &Hello {
            version: PROTOCOL_VERSION,
            access,
        },
        HELLO_LIMIT,
    )?;
    match receive_frame(&mut channel, HELLO_LIMIT)? {
        Permit::Proceed => Ok(channel),
        Permit::InvalidInvitation => Err(CoreError::Lan(PAIRING_REJECTED)),
        Permit::NotPaired => Err(CoreError::LanUnpaired),
        Permit::Upgrade => Err(CoreError::Lan("请将两台设备上的 BiliMusic 更新到相同版本")),
    }
}

impl Endpoint {
    fn certificate_der(&self) -> Result<Vec<u8>, CoreError> {
        URL_SAFE_NO_PAD
            .decode(&self.certificate)
            .map_err(|_| CoreError::Invalid("配对码中的证书无效"))
    }
}

impl Invitation {
    fn decode(code: &str) -> Result<Self, CoreError> {
        let invalid = CoreError::Invalid("配对码无效，请粘贴电脑上显示的完整配对码");
        let code = code.trim();
        if code.len() > 4 * 1024 {
            return Err(invalid);
        }
        let encoded = code.strip_prefix(PREFIX).ok_or(CoreError::Invalid(
            "配对码无效，请粘贴电脑上显示的完整配对码",
        ))?;
        let code = URL_SAFE_NO_PAD
            .decode(encoded)
            .map_err(|_| CoreError::Invalid("配对码格式无效"))?;
        let invitation: Self =
            serde_json::from_slice(&code).map_err(|_| CoreError::Invalid("配对码格式无效"))?;
        if !valid_secret(&invitation.ticket, 32) || !allowed_address(invitation.endpoint.address) {
            return Err(invalid);
        }
        Ok(invitation)
    }
}

fn valid_secret(value: &str, length: usize) -> bool {
    URL_SAFE_NO_PAD
        .decode(value)
        .is_ok_and(|bytes| bytes.len() == length)
}

fn random_secret(length: usize) -> String {
    let mut bytes = vec![0u8; length];
    rand::rng().fill(&mut bytes[..]);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

fn storage(engine: &Inner) -> Result<MutexGuard<'_, Storage>, CoreError> {
    engine
        .storage
        .lock()
        .map_err(|_| CoreError::Lan("音乐库暂时无法读取，请重启应用"))
}
