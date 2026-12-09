use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpStream};
use std::sync::Arc;
use std::time::{Duration, Instant};

use rustls::pki_types::{CertificateDer, ServerName};
use rustls::{ClientConfig, ClientConnection, RootCertStore, StreamOwned};
use serde::{Serialize, de::DeserializeOwned};

use crate::CoreError;

const NETWORK: CoreError = CoreError::Lan("无法连接电脑，请确认设备在同一局域网、电脑同步已开启");
pub(super) const CERTIFICATE_NAME: &str = "bilimusic.lan";
pub(super) const HELLO_LIMIT: usize = 4 * 1024;
pub(super) const LIBRARY_LIMIT: usize = 8 * 1024 * 1024;
const SESSION_TIME: Duration = Duration::from_secs(12);

pub(super) fn allowed_address(address: Ipv4Addr) -> bool {
    address.is_private() || (cfg!(test) && address.is_loopback())
}

pub(super) fn connect(
    address: Ipv4Addr,
    port: u16,
    der: Vec<u8>,
) -> Result<StreamOwned<ClientConnection, DeadlineStream>, CoreError> {
    if !allowed_address(address) || port == 0 {
        return Err(CoreError::Invalid("配对码中的局域网地址无效"));
    }
    let mut certificates = RootCertStore::empty();
    certificates
        .add(CertificateDer::from(der.clone()))
        .map_err(|_| CoreError::Invalid("配对码中的证书无效"))?;
    let config =
        ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
            .with_protocol_versions(&[&rustls::version::TLS13])
            .map_err(|_| NETWORK)?
            .with_root_certificates(certificates)
            .with_no_client_auth();
    let mut tls = ClientConnection::new(
        Arc::new(config),
        ServerName::try_from(CERTIFICATE_NAME).unwrap(),
    )
    .map_err(|_| NETWORK)?;
    let socket =
        TcpStream::connect_timeout(&SocketAddr::from((address, port)), Duration::from_secs(4))
            .map_err(|_| NETWORK)?;
    let mut socket = DeadlineStream::new(socket);
    while tls.is_handshaking() {
        tls.complete_io(&mut socket).map_err(|_| NETWORK)?;
    }
    if !tls
        .peer_certificates()
        .and_then(|chain| chain.first())
        .is_some_and(|leaf| leaf.as_ref() == der)
    {
        return Err(CoreError::Lan("电脑的配对证书已变化，请重新配对"));
    }
    Ok(StreamOwned::new(tls, socket))
}

pub(super) fn send_frame<T: Serialize>(
    stream: &mut impl Write,
    value: &T,
    limit: usize,
) -> Result<(), CoreError> {
    let payload = serde_json::to_vec(value)?;
    if payload.len() > limit {
        return Err(CoreError::Lan("歌单数据过大，无法同步"));
    }
    stream
        .write_all(&(payload.len() as u32).to_be_bytes())
        .map_err(|_| NETWORK)?;
    stream.write_all(&payload).map_err(|_| NETWORK)?;
    stream.flush().map_err(|_| NETWORK)
}

pub(super) fn receive_frame<T: DeserializeOwned>(
    stream: &mut impl Read,
    limit: usize,
) -> Result<T, CoreError> {
    let mut bytes = [0u8; 4];
    stream.read_exact(&mut bytes).map_err(|_| NETWORK)?;
    let length = u32::from_be_bytes(bytes) as usize;
    if length == 0 || length > limit {
        return Err(CoreError::Lan("收到的同步数据大小无效"));
    }
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).map_err(|_| NETWORK)?;
    serde_json::from_slice(&payload).map_err(|_| CoreError::Lan("无法读取收到的同步数据"))
}

pub(super) struct DeadlineStream {
    socket: TcpStream,
    expiry: Instant,
}

impl DeadlineStream {
    pub(super) fn new(socket: TcpStream) -> Self {
        Self {
            socket,
            expiry: Instant::now() + SESSION_TIME,
        }
    }

    fn timeout(&self) -> io::Result<Duration> {
        self.expiry
            .checked_duration_since(Instant::now())
            .filter(|time| !time.is_zero())
            .ok_or_else(|| io::Error::new(io::ErrorKind::TimedOut, "LAN exchange timed out"))
    }
}

impl Read for DeadlineStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.socket.set_read_timeout(Some(self.timeout()?))?;
        self.socket.read(buf)
    }
}

impl Write for DeadlineStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.socket.set_write_timeout(Some(self.timeout()?))?;
        self.socket.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.socket.flush()
    }
}
