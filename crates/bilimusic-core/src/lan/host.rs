use std::io;
use std::net::{IpAddr, Ipv4Addr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

use rustls::pki_types::{CertificateDer, PrivatePkcs8KeyDer};
use rustls::{ServerConfig, ServerConnection, StreamOwned};
use subtle::ConstantTimeEq;

use super::*;
use transport::{CERTIFICATE_NAME, DeadlineStream};

#[cfg(test)]
mod tests;

const HOST_KEY: &str = "sync_host";
const PORT: u16 = 48669;
const MAX_DEVICES: usize = 16;
const PAIR_LIFETIME: Duration = Duration::from_secs(300);

#[derive(Default)]
pub(super) struct HostState(Mutex<Option<RunningHost>>);

#[derive(Clone, Deserialize, Serialize)]
struct HostSettings {
    enabled: bool,
    endpoint: Endpoint,
    private_key: String,
    devices: Vec<Device>,
    last_sync: Option<u64>,
}

#[derive(Clone, Deserialize, Serialize)]
struct Device {
    id: String,
    name: String,
    secret: String,
}

struct HostData {
    settings: HostSettings,
    invitation: Option<(Instant, Invitation)>,
}

struct SharedHost {
    data: Mutex<HostData>,
    running: AtomicBool,
    revision: AtomicU64,
    clients: AtomicUsize,
}

struct RunningHost(Arc<SharedHost>, Option<thread::JoinHandle<()>>);

impl Drop for RunningHost {
    fn drop(&mut self) {
        self.0.running.store(false, Ordering::Release);
        if let Some(listener) = self.1.take() {
            let _ = listener.join();
        }
    }
}

impl HostState {
    pub(super) fn revision(&self) -> u64 {
        self.0
            .try_lock()
            .ok()
            .and_then(|running| {
                running
                    .as_ref()
                    .map(|host| host.0.revision.load(Ordering::Acquire))
            })
            .unwrap_or_default()
    }

    pub(super) fn restore(&self, engine: &Arc<Inner>) {
        let Ok(mut host) = self.0.lock() else {
            return;
        };
        let saved = storage(engine).and_then(|db| db.lan_get::<HostSettings>(HOST_KEY));
        if let Ok(Some(saved)) = saved
            && saved.enabled
            && addresses().contains(&saved.endpoint.address)
        {
            *host = RunningHost::open(engine, saved).ok();
        }
    }

    pub(super) fn status(&self, engine: &Inner) -> Result<Value, CoreError> {
        let host = self.0.lock().map_err(|_| unavailable())?;
        let (settings, code, revision) = if let Some(host) = host.as_ref() {
            let data = host.0.data.lock().map_err(|_| unavailable())?;
            let code = data
                .invitation
                .as_ref()
                .filter(|(expiry, _)| *expiry > Instant::now())
                .map(|(_, invite)| {
                    serde_json::to_vec(invite)
                        .map(|data| format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(data)))
                })
                .transpose()?;
            (
                Some(data.settings.clone()),
                code,
                host.0.revision.load(Ordering::Acquire),
            )
        } else {
            (storage(engine)?.lan_get(HOST_KEY)?, None, 0)
        };
        let address = settings.as_ref().map(|settings| settings.endpoint.address);
        let devices = settings
            .as_ref()
            .map_or(&[][..], |saved| &saved.devices[..]);
        Ok(json!({
            "running": host.is_some(),
            "address": address,
            "addresses": addresses(),
            "pairing_code": code,
            "devices": devices.iter().map(|device| json!({"id": device.id, "name": device.name})).collect::<Vec<_>>(),
            "last_sync": settings.and_then(|saved| saved.last_sync),
            "revision": revision,
        }))
    }

    pub(super) fn dispatch(&self, engine: &Arc<Inner>, request: Request) -> Result<(), CoreError> {
        let mut host = self.0.lock().map_err(|_| unavailable())?;
        match request {
            Request::LanStart { address } => {
                if host.is_some() {
                    return Ok(());
                }
                let interfaces = addresses();
                let selected = address
                    .as_deref()
                    .and_then(|value| value.parse().ok())
                    .filter(|ip| interfaces.contains(ip))
                    .or_else(|| {
                        address
                            .is_none()
                            .then(|| interfaces.first().copied())
                            .flatten()
                    })
                    .ok_or(CoreError::Lan(
                        "未找到可用的局域网地址，请先连接 Wi-Fi 或有线网络",
                    ))?;
                let old: Option<HostSettings> = storage(engine)?.lan_get(HOST_KEY)?;
                let mut settings = match old {
                    Some(settings) => settings,
                    None => make_settings(selected)?,
                };
                settings.endpoint.address = selected;
                settings.enabled = true;
                let running = RunningHost::open(engine, settings)?;
                let settings = running
                    .0
                    .data
                    .lock()
                    .map_err(|_| unavailable())?
                    .settings
                    .clone();
                storage(engine)?.lan_set(HOST_KEY, &settings)?;
                *host = Some(running);
            }
            Request::LanStop => {
                if let Some(running) = host.as_ref() {
                    let data = running.0.data.lock().map_err(|_| unavailable())?;
                    let mut settings = data.settings.clone();
                    settings.enabled = false;
                    storage(engine)?.lan_set(HOST_KEY, &settings)?;
                    running.0.running.store(false, Ordering::Release);
                } else {
                    let db = storage(engine)?;
                    if let Some(mut settings) = db.lan_get::<HostSettings>(HOST_KEY)? {
                        settings.enabled = false;
                        db.lan_set(HOST_KEY, &settings)?;
                    }
                }
                host.take();
            }
            Request::LanInvite => {
                let running = host.as_ref().ok_or(CoreError::Lan("请先开启局域网同步"))?;
                let mut data = running.0.data.lock().map_err(|_| unavailable())?;
                if data.settings.devices.len() >= MAX_DEVICES {
                    return Err(CoreError::Lan("已达到配对设备数量上限，请先移除旧设备"));
                }
                data.invitation = Some((
                    Instant::now() + PAIR_LIFETIME,
                    Invitation {
                        endpoint: data.settings.endpoint.clone(),
                        ticket: random_secret(32),
                    },
                ));
            }
            Request::LanForget {
                device_id: Some(id),
            } => {
                if let Some(running) = host.as_ref() {
                    let mut data = running.0.data.lock().map_err(|_| unavailable())?;
                    let mut settings = data.settings.clone();
                    settings.devices.retain(|device| device.id != id);
                    storage(engine)?.lan_set(HOST_KEY, &settings)?;
                    data.settings = settings;
                } else {
                    let db = storage(engine)?;
                    if let Some(mut settings) = db.lan_get::<HostSettings>(HOST_KEY)? {
                        settings.devices.retain(|device| device.id != id);
                        db.lan_set(HOST_KEY, &settings)?;
                    }
                }
            }
            _ => return Err(CoreError::Invalid("无法执行此同步操作")),
        }
        Ok(())
    }
}

fn make_settings(address: Ipv4Addr) -> Result<HostSettings, CoreError> {
    let cert = rcgen::generate_simple_self_signed(vec![CERTIFICATE_NAME.into()])
        .map_err(|_| unavailable())?;
    Ok(HostSettings {
        enabled: false,
        endpoint: Endpoint {
            address,
            port: PORT,
            certificate: URL_SAFE_NO_PAD.encode(cert.cert.der()),
        },
        private_key: URL_SAFE_NO_PAD.encode(cert.key_pair.serialize_der()),
        devices: Vec::new(),
        last_sync: None,
    })
}

fn addresses() -> Vec<Ipv4Addr> {
    let interfaces = if_addrs::get_if_addrs().unwrap_or_default();
    let mut addresses: Vec<_> = interfaces
        .iter()
        .filter_map(|interface| match interface.ip() {
            IpAddr::V4(ip) if allowed_address(ip) => Some(ip),
            _ => None,
        })
        .collect();
    addresses.sort_unstable();
    addresses.dedup();
    addresses
}

fn unavailable() -> CoreError {
    CoreError::Lan("局域网同步暂时无法打开，请重试")
}

impl RunningHost {
    fn open(engine: &Arc<Inner>, mut settings: HostSettings) -> Result<Self, CoreError> {
        let address = settings.endpoint.address;
        let port = settings.endpoint.port;
        let listen = TcpListener::bind((address, port))
            .or_else(|error| {
                if error.kind() == io::ErrorKind::AddrInUse {
                    TcpListener::bind((address, 0))
                } else {
                    Err(error)
                }
            })
            .map_err(|_| unavailable())?;
        listen.set_nonblocking(true).map_err(|_| unavailable())?;
        settings.endpoint.port = listen.local_addr().map_err(|_| unavailable())?.port();
        let cert = CertificateDer::from(settings.endpoint.certificate_der()?);
        let key = URL_SAFE_NO_PAD
            .decode(&settings.private_key)
            .map_err(|_| unavailable())?;
        let tls =
            ServerConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
                .with_protocol_versions(&[&rustls::version::TLS13])
                .map_err(|_| unavailable())?
                .with_no_client_auth()
                .with_single_cert(vec![cert], PrivatePkcs8KeyDer::from(key).into())
                .map_err(|_| unavailable())?;
        let host = Arc::new(SharedHost {
            data: Mutex::new(HostData {
                settings,
                invitation: None,
            }),
            running: AtomicBool::new(true),
            revision: AtomicU64::new(0),
            clients: AtomicUsize::new(0),
        });
        let active = Arc::clone(&host);
        let weak = Arc::downgrade(engine);
        let listener = thread::Builder::new()
            .name("music-lan-host".into())
            .spawn(move || serve(listen, active, weak, Arc::new(tls)))
            .map_err(|_| unavailable())?;
        Ok(Self(host, Some(listener)))
    }
}

fn serve(listen: TcpListener, host: Arc<SharedHost>, engine: Weak<Inner>, tls: Arc<ServerConfig>) {
    while host.running.load(Ordering::Acquire) {
        match listen.accept() {
            Ok((socket, address)) => {
                if !matches!(address.ip(), IpAddr::V4(ip) if allowed_address(ip))
                    || host.clients.load(Ordering::Relaxed) >= 8
                {
                    continue;
                }
                host.clients.fetch_add(1, Ordering::Relaxed);
                let (active, engine, tls) = (Arc::clone(&host), engine.clone(), Arc::clone(&tls));
                if thread::Builder::new()
                    .name("music-lan-peer".into())
                    .spawn(move || {
                        if let Some(engine) = engine.upgrade() {
                            let _ = exchange(socket, tls, &active, &engine);
                        }
                        active.clients.fetch_sub(1, Ordering::Relaxed);
                    })
                    .is_err()
                {
                    host.clients.fetch_sub(1, Ordering::Relaxed);
                }
            }
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(60))
            }
            Err(_) => thread::sleep(Duration::from_millis(120)),
        }
    }
}

fn exchange(
    socket: TcpStream,
    tls: Arc<ServerConfig>,
    host: &SharedHost,
    engine: &Inner,
) -> Result<(), CoreError> {
    socket.set_nonblocking(false).map_err(|_| unavailable())?;
    let tls = ServerConnection::new(tls).map_err(|_| unavailable())?;
    let mut channel = StreamOwned::new(tls, DeadlineStream::new(socket));
    let hello: Hello = receive_frame(&mut channel, HELLO_LIMIT)?;
    if let Access::Leave { ref device, .. } = hello.access {
        let mut data = host.data.lock().map_err(|_| unavailable())?;
        let permit = authorize(&data, &hello);
        if host.running.load(Ordering::Acquire) && matches!(permit, Permit::Proceed) {
            let mut settings = data.settings.clone();
            settings.devices.retain(|peer| peer.id != *device);
            storage(engine)?.lan_set(HOST_KEY, &settings)?;
            data.settings = settings;
        }
        return send_frame(&mut channel, &permit, HELLO_LIMIT);
    }
    let permit = {
        let data = host.data.lock().map_err(|_| unavailable())?;
        authorize(&data, &hello)
    };
    send_frame(&mut channel, &permit, HELLO_LIMIT)?;
    if !matches!(permit, Permit::Proceed) {
        return Ok(());
    }
    let mut exchange: Exchange = receive_frame(&mut channel, LIBRARY_LIMIT)?;
    exchange.library.validate()?;
    exchange.previous.validate()?;
    let mut data = host.data.lock().map_err(|_| unavailable())?;
    if !host.running.load(Ordering::Acquire) || !matches!(authorize(&data, &hello), Permit::Proceed)
    {
        return Err(unavailable());
    }
    let mut settings = data.settings.clone();
    let paired = if let Access::Pair {
        device,
        secret,
        name,
        ..
    } = hello.access
    {
        settings.devices.push(Device {
            id: device,
            secret,
            name,
        });
        exchange.previous = LanLibrary::default();
        true
    } else {
        false
    };
    settings.last_sync = Some(timestamp());
    let (library, changed) = match storage(engine)?.lan_merge(
        &exchange.library,
        &exchange.previous,
        (HOST_KEY, &settings),
        Some(SHARED_LIBRARY_LIMIT),
    ) {
        Ok(library) => library,
        Err(CoreError::LanSize) => {
            drop(data);
            return send_frame(&mut channel, &ExchangeReply::TooLarge, LIBRARY_LIMIT);
        }
        Err(error) => return Err(error),
    };
    data.settings = settings;
    if paired {
        data.invitation = None;
    }
    if changed {
        host.revision.fetch_add(1, Ordering::Release);
    }
    drop(data);
    send_frame(
        &mut channel,
        &ExchangeReply::Library(library),
        LIBRARY_LIMIT,
    )
}

fn authorize(data: &HostData, hello: &Hello) -> Permit {
    if hello.version != PROTOCOL_VERSION {
        return Permit::Upgrade;
    }
    match &hello.access {
        Access::Pair {
            ticket,
            device,
            secret,
            name,
        } => {
            let valid = data
                .invitation
                .as_ref()
                .is_some_and(|(expiry, invitation)| {
                    *expiry > Instant::now()
                        && bool::from(invitation.ticket.as_bytes().ct_eq(ticket.as_bytes()))
                })
                && data.settings.devices.len() < MAX_DEVICES
                && !data.settings.devices.iter().any(|peer| peer.id == *device)
                && valid_secret(device, 16)
                && valid_secret(secret, 32)
                && !name.trim().is_empty()
                && name.chars().count() <= 40
                && !name.chars().any(char::is_control);
            if valid {
                Permit::Proceed
            } else {
                Permit::InvalidInvitation
            }
        }
        Access::Sync { device, secret } | Access::Leave { device, secret } => {
            let authorized = data.settings.devices.iter().any(|peer| {
                peer.id == *device && bool::from(peer.secret.as_bytes().ct_eq(secret.as_bytes()))
            });
            if authorized {
                Permit::Proceed
            } else {
                Permit::NotPaired
            }
        }
    }
}
