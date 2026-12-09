use serde::Deserialize;

use super::*;

#[derive(Default, Deserialize)]
pub(crate) struct LanStatus {
    pub host: HostStatus,
}

#[derive(Default, Deserialize)]
pub(crate) struct HostStatus {
    pub running: bool,
    pub address: Option<String>,
    pub addresses: Vec<String>,
    pub pairing_code: Option<String>,
    pub devices: Vec<Device>,
    pub last_sync: Option<u64>,
}

#[derive(Deserialize)]
pub(crate) struct Device {
    pub id: String,
    pub name: String,
}

#[derive(Default)]
pub(crate) struct LanSync {
    pub status: LanStatus,
    pub selected_address: Option<String>,
    pub busy: bool,
    pub message: Option<String>,
    fetched: Option<Instant>,
    revision: u64,
    generation: u64,
}

impl Player {
    pub(crate) fn request_lan(&mut self, request: Value, cx: &mut Context<Self>) {
        if self.lan.busy {
            return;
        }
        let background_refresh = request["op"] == "lan_status";
        if !background_refresh {
            self.lan.message = None;
        }
        self.lan.busy = !background_refresh;
        self.lan.generation = self.lan.generation.wrapping_add(1);
        let generation = self.lan.generation;
        self.lan.fetched = Some(Instant::now());
        let tx = self.tx.clone();
        let engine = self.engine.clone();
        thread::spawn(move || {
            let result = call(&engine, request);
            let _ = tx.send(Reply::Lan(generation, result));
        });
        if !background_refresh {
            cx.notify();
        }
    }

    pub(crate) fn receive_lan(
        &mut self,
        generation: u64,
        result: Result<LanStatus, ServiceError>,
        cx: &mut Context<Self>,
    ) {
        if generation != self.lan.generation {
            return;
        }
        self.lan.busy = false;
        match result {
            Ok(status) => {
                self.lan.selected_address = self
                    .lan
                    .selected_address
                    .take()
                    .filter(|address| status.host.addresses.contains(address))
                    .or_else(|| {
                        status
                            .host
                            .address
                            .clone()
                            .filter(|address| status.host.addresses.contains(address))
                    })
                    .or_else(|| status.host.addresses.first().cloned());
                self.lan.status = status;
            }
            Err(error) => self.lan.message = Some(error.message),
        }
        cx.notify();
    }

    pub(crate) fn poll_lan(&mut self, cx: &mut Context<Self>) {
        let revision = self.engine.lan_library_revision();
        if revision != self.lan.revision
            && let Ok(snapshot) = call(&self.engine, json!({"op":"snapshot"}))
        {
            self.lan.revision = revision;
            self.snapshot = snapshot;
            if self
                .selected_list
                .is_some_and(|id| !self.snapshot.playlists.iter().any(|list| list.id == id))
            {
                self.selected_list = Some(LIKED_PLAYLIST_ID);
            }
            cx.notify();
        }
        if self.page == Page::Settings
            && !self.mini.active()
            && self
                .lan
                .fetched
                .is_none_or(|last| last.elapsed() >= Duration::from_secs(2))
        {
            self.request_lan(json!({"op":"lan_status"}), cx);
        }
    }

    pub(crate) fn copy_lan_code(&mut self, cx: &mut Context<Self>) {
        if let Some(code) = self.lan.status.host.pairing_code.clone() {
            cx.write_to_clipboard(gpui::ClipboardItem::new_string(code));
            self.lan.message = Some("配对码已复制，请在手机上打开「局域网同步」并粘贴。".into());
            cx.notify();
        }
    }
}
