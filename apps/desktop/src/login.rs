use crate::{
    Reply as PlayerReply,
    login_qr::LoginQr,
    model::{ServiceError, call},
};
use bilimusic_core::Engine;
use serde::Deserialize;
use serde_json::json;
use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
const RETRY_INTERVAL: Duration = Duration::from_secs(4);

#[derive(Default)]
pub(crate) struct Login {
    pub(crate) session: Session,
    pub(crate) flow: Flow,
    pub(crate) checking: bool,
    pub(crate) awaiting_code: bool,
    pub(crate) message: Option<String>,
    generation: u64,
}

#[derive(Default)]
pub(crate) enum Session {
    #[default]
    Guest,
    Expired,
    SignedIn {
        name: String,
        persistent: bool,
    },
}

#[derive(Default)]
pub(crate) enum Flow {
    #[default]
    Idle,
    Starting,
    Code(Attempt),
    SigningOut,
}

pub(crate) struct Attempt {
    id: String,
    pub(crate) code: Arc<LoginQr>,
    pub(crate) scanned: bool,
    expires_at: Instant,
    next_poll: Instant,
    polling: bool,
}

#[derive(Deserialize)]
struct CodeResponse {
    attempt_id: String,
    modules: Vec<String>,
    expires_in: u64,
}

#[derive(Deserialize)]
struct StatusResponse {
    status: Status,
    account: Option<Profile>,
    #[serde(default)]
    persistent: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "snake_case")]
enum Status {
    Guest,
    Waiting,
    Scanned,
    Expired,
    Cancelled,
    LoggedIn,
}

#[derive(Deserialize)]
struct Profile {
    name: String,
}

pub(crate) struct Reply {
    generation: u64,
    response: Response,
}

enum Response {
    Status(Result<StatusResponse, ServiceError>),
    Restored(StatusResponse),
    Started(Result<CodeResponse, ServiceError>),
    Polled(Result<StatusResponse, ServiceError>),
    SignedOut(Result<StatusResponse, ServiceError>),
}

enum Job {
    Status,
    Start,
    Poll(String),
    Cancel(String),
    SignOut,
}

type ReplySender = mpsc::Sender<PlayerReply>;

impl Login {
    pub(crate) fn refresh(&mut self, engine: &Engine, replies: &ReplySender) {
        if !matches!(self.flow, Flow::Idle) || self.checking {
            return;
        }
        self.checking = true;
        self.dispatch(Job::Status, engine, replies);
    }

    pub(crate) fn start(&mut self, engine: &Engine, replies: &ReplySender) {
        if !matches!(self.flow, Flow::Idle) || self.checking || self.awaiting_code {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.flow = Flow::Starting;
        self.awaiting_code = true;
        self.message = None;
        self.dispatch(Job::Start, engine, replies);
    }

    pub(crate) fn cancel(&mut self, engine: &Engine, replies: &ReplySender) -> bool {
        if !matches!(self.flow, Flow::Starting | Flow::Code(_)) {
            return false;
        }
        self.generation = self.generation.wrapping_add(1);
        if let Flow::Code(attempt) = std::mem::take(&mut self.flow) {
            self.dispatch(Job::Cancel(attempt.id), engine, replies);
        }
        self.message = None;
        true
    }

    pub(crate) fn sign_out(&mut self, engine: &Engine, replies: &ReplySender) {
        if !matches!(self.flow, Flow::Idle) || self.checking {
            return;
        }
        self.generation = self.generation.wrapping_add(1);
        self.flow = Flow::SigningOut;
        self.message = None;
        self.dispatch(Job::SignOut, engine, replies);
    }

    pub(crate) fn tick(&mut self, engine: &Engine, replies: &ReplySender) -> bool {
        let Flow::Code(attempt) = &mut self.flow else {
            return false;
        };
        let now = Instant::now();
        if now >= attempt.expires_at {
            self.cancel(engine, replies);
            self.message = Some("二维码已过期，请重新获取。".into());
            return true;
        }
        if !attempt.polling && now >= attempt.next_poll {
            attempt.polling = true;
            let job = Job::Poll(attempt.id.clone());
            self.dispatch(job, engine, replies);
        }
        false
    }

    pub(crate) fn receive(&mut self, reply: Reply, engine: &Engine, replies: &ReplySender) -> bool {
        let started = matches!(reply.response, Response::Started(_) | Response::Restored(_));
        if started {
            self.awaiting_code = false;
        }
        if reply.generation != self.generation {
            if let Response::Started(Ok(code)) = reply.response {
                self.dispatch(Job::Cancel(code.attempt_id), engine, replies);
            }
            return started;
        }
        match reply.response {
            Response::Status(result) => {
                self.checking = false;
                match result {
                    Ok(status) => self.set_session(status),
                    Err(error) => self.message = Some(error.message),
                }
            }
            Response::Restored(status) => {
                self.flow = Flow::Idle;
                self.set_session(status);
            }
            Response::Started(result) => match result {
                Ok(code) => {
                    if let Some(matrix) = LoginQr::from_rows(&code.modules)
                        && (1..=600).contains(&code.expires_in)
                    {
                        let now = Instant::now();
                        self.flow = Flow::Code(Attempt {
                            id: code.attempt_id,
                            code: Arc::new(matrix),
                            scanned: false,
                            expires_at: now + Duration::from_secs(code.expires_in),
                            next_poll: now + POLL_INTERVAL,
                            polling: false,
                        });
                    } else {
                        self.dispatch(Job::Cancel(code.attempt_id), engine, replies);
                        self.flow = Flow::Idle;
                        self.message = Some("无法显示登录二维码，请重新获取。".into());
                    }
                }
                Err(error) => {
                    self.flow = Flow::Idle;
                    self.message = Some(error.message);
                }
            },
            Response::Polled(result) => self.receive_poll(result),
            Response::SignedOut(result) => {
                self.flow = Flow::Idle;
                match result {
                    Ok(status) => self.set_session(status),
                    Err(error) => {
                        self.message = Some(error.message);
                        self.refresh(engine, replies);
                    }
                }
            }
        }
        true
    }

    fn receive_poll(&mut self, result: Result<StatusResponse, ServiceError>) {
        let Flow::Code(attempt) = &mut self.flow else {
            return;
        };
        attempt.polling = false;
        match result {
            Ok(status) => {
                self.message = None;
                match status.status {
                    Status::Waiting | Status::Scanned => {
                        attempt.next_poll = Instant::now() + POLL_INTERVAL;
                        attempt.scanned |= matches!(status.status, Status::Scanned);
                    }
                    Status::LoggedIn => {
                        self.flow = Flow::Idle;
                        self.set_session(status);
                    }
                    Status::Expired => {
                        self.flow = Flow::Idle;
                        self.message = Some("二维码已过期，请重新获取。".into());
                    }
                    Status::Cancelled | Status::Guest => {
                        self.flow = Flow::Idle;
                        self.message = Some("扫码已结束，请重新获取二维码。".into());
                    }
                }
            }
            Err(_) => {
                attempt.next_poll = Instant::now() + RETRY_INTERVAL;
                self.message = Some("暂时无法检查扫码状态，正在重试。".into());
            }
        }
    }

    fn set_session(&mut self, status: StatusResponse) {
        self.session = match (status.status, status.account) {
            (Status::LoggedIn, Some(account)) => Session::SignedIn {
                name: account.name,
                persistent: status.persistent,
            },
            (Status::Expired, _) => Session::Expired,
            _ => Session::Guest,
        };
    }

    fn dispatch(&self, job: Job, engine: &Engine, replies: &ReplySender) {
        let engine = engine.clone();
        let replies = replies.clone();
        let generation = self.generation;
        thread::spawn(move || {
            let response = match job {
                Job::Status => Response::Status(call(&engine, json!({"op":"auth_status"}))),
                Job::Start => {
                    match call::<StatusResponse>(&engine, json!({"op":"auth_try_legacy"})) {
                        Ok(status) if matches!(status.status, Status::LoggedIn) => {
                            Response::Restored(status)
                        }
                        _ => Response::Started(call(&engine, json!({"op":"auth_start"}))),
                    }
                }
                Job::Poll(attempt) => Response::Polled(call(
                    &engine,
                    json!({"op":"auth_poll","attempt_id":attempt}),
                )),
                Job::Cancel(attempt) => {
                    engine.call(&json!({"op":"auth_cancel","attempt_id":attempt}).to_string());
                    return;
                }
                Job::SignOut => Response::SignedOut(call(&engine, json!({"op":"auth_logout"}))),
            };
            let _ = replies.send(PlayerReply::Auth(Reply {
                generation,
                response,
            }));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        time::{SystemTime, UNIX_EPOCH},
    };

    struct TestDirectory(PathBuf);

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn cancelled_attempt_cannot_apply_a_late_success() {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = TestDirectory(std::env::temp_dir().join(format!(
            "bilimusic-login-{}-{timestamp}",
            std::process::id()
        )));
        let engine = Engine::open(&directory.0).unwrap();
        let (replies, _) = mpsc::channel();
        let mut login = Login {
            flow: Flow::Starting,
            awaiting_code: true,
            ..Default::default()
        };
        assert!(login.cancel(&engine, &replies));
        let account = StatusResponse {
            status: Status::LoggedIn,
            account: Some(Profile {
                name: "旧请求".into(),
            }),
            persistent: false,
        };
        assert!(!login.receive(
            Reply {
                generation: 0,
                response: Response::Polled(Ok(account)),
            },
            &engine,
            &replies,
        ));
        assert!(matches!(login.session, Session::Guest));
        assert!(matches!(login.flow, Flow::Idle));
        assert!(login.awaiting_code);
    }
}
