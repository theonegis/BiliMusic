use super::*;

// Keep this per-device setting out of the synced playback session and mobile API.
pub(super) struct WindowSettings {
    file: PathBuf,
    pub(super) close_to_tray: bool,
}

impl WindowSettings {
    pub(super) fn load(data: &std::path::Path) -> Self {
        let file = data.join("window-settings.json");
        let close_to_tray = std::fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
            .and_then(|settings| settings["close_to_tray"].as_bool())
            .unwrap_or(true);
        Self {
            file,
            close_to_tray,
        }
    }

    fn save(&mut self, close_to_tray: bool) -> std::io::Result<()> {
        if close_to_tray != self.close_to_tray {
            let mut tmp = tempfile::NamedTempFile::new_in(self.file.parent().unwrap())?;
            serde_json::to_writer(&mut tmp, &json!({ "close_to_tray": close_to_tray }))?;
            tmp.persist(&self.file)?;
            self.close_to_tray = close_to_tray;
        }
        Ok(())
    }
}

impl Player {
    pub(super) fn change_close_behavior(&mut self, to_tray: bool, cx: &mut Context<Self>) {
        if self.window_settings.save(to_tray).is_err() {
            self.fail("无法保存窗口关闭设置。", false, cx);
        } else {
            cx.notify();
        }
    }

    // Both the custom X and the platform close request arrive here. Keep the
    // same GPUI window alive so the audio worker and media session stay bound.
    pub(super) fn close_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.flush(true);
        if !self.window_settings.close_to_tray {
            cx.quit();
        } else if self.tray.as_ref().is_some_and(tray::Tray::available) && tray::hide(window, cx) {
            self.hidden_in_tray = true;
        } else {
            // Without a reachable tray, the taskbar must still offer a way back.
            window.minimize_window();
        }
    }

    pub(super) fn show_window(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.hidden_in_tray = false;
        tray::show(window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn close_defaults_to_tray_and_both_choices_survive_a_restart() {
        let dir = tempfile::tempdir().unwrap();
        let mut settings = WindowSettings::load(dir.path());
        assert!(settings.close_to_tray);
        for enabled in [false, true] {
            settings.save(enabled).unwrap();
            settings = WindowSettings::load(dir.path());
            assert_eq!(settings.close_to_tray, enabled);
        }
    }

    #[test]
    fn damaged_settings_default_to_tray_and_failed_writes_do_not_change_the_choice() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("window-settings.json"), b"{").unwrap();
        let mut settings = WindowSettings::load(dir.path());
        assert!(settings.close_to_tray);
        dir.close().unwrap();
        assert!(settings.save(false).is_err());
        assert!(settings.close_to_tray);
    }
}
