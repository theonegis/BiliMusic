use bilimusic_core::{AccountStore, CoreError};
use std::{
    fs::{self, DirBuilder, File, Metadata, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};
use tempfile::NamedTempFile;

const SESSION_FILE: &str = "bilibili-session.json";
const LEGACY_RETIRED: &str = "legacy-session-retired";
const MAX_SESSION_BYTES: usize = 10_000;

pub(crate) struct DesktopAccountStore {
    directory: PathBuf,
}

impl DesktopAccountStore {
    pub(crate) fn new(data_directory: &Path) -> Self {
        Self {
            directory: data_directory.join("account"),
        }
    }

    fn private_directory(&self) -> Result<bool, CoreError> {
        match missing_as_none(fs::symlink_metadata(&self.directory))? {
            Some(metadata) if metadata.is_dir() && private(&metadata) => Ok(true),
            Some(_) => Err(CoreError::SecureStorage),
            None => Ok(false),
        }
    }

    fn ensure_directory(&self) -> Result<(), CoreError> {
        let mut builder = DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        match builder.create(&self.directory) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(CoreError::SecureStorage),
        }
        if !self.private_directory()? {
            return Err(CoreError::SecureStorage);
        }
        Ok(())
    }

    fn remove_session(&self) -> Result<(), CoreError> {
        if !self.private_directory()? {
            return Ok(());
        }
        // Remember the deletion so the legacy vault cannot restore a signed-out account.
        let marker = self.directory.join(LEGACY_RETIRED);
        match OpenOptions::new().write(true).create_new(true).open(marker) {
            Ok(file) => file.sync_all().map_err(|_| CoreError::SecureStorage)?,
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(_) => return Err(CoreError::SecureStorage),
        }
        missing_as_none(fs::remove_file(self.directory.join(SESSION_FILE)))?;
        Ok(())
    }
}

impl AccountStore for DesktopAccountStore {
    fn load(&self) -> Result<Option<String>, CoreError> {
        if !self.private_directory()? {
            return Ok(None);
        }
        let path = self.directory.join(SESSION_FILE);
        let Some(metadata) = missing_as_none(fs::symlink_metadata(&path))? else {
            return Ok(None);
        };
        if !metadata.is_file() || !private(&metadata) {
            return Err(CoreError::SecureStorage);
        }
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|file| {
                file.take((MAX_SESSION_BYTES + 1) as u64)
                    .read_to_end(&mut bytes)
            })
            .map_err(|_| CoreError::SecureStorage)?;
        if bytes.len() > MAX_SESSION_BYTES {
            return Err(CoreError::SecureStorage);
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| CoreError::SecureStorage)
    }

    fn load_legacy(&self, allow_interaction: bool) -> Result<Option<String>, CoreError> {
        if self.private_directory()?
            && missing_as_none(fs::symlink_metadata(self.directory.join(LEGACY_RETIRED)))?.is_some()
        {
            return Ok(None);
        }
        legacy::load(allow_interaction)
    }

    fn store(&self, value: Option<&str>) -> Result<(), CoreError> {
        let Some(value) = value else {
            return self.remove_session();
        };
        if value.len() > MAX_SESSION_BYTES {
            return Err(CoreError::SecureStorage);
        }
        self.ensure_directory()?;
        let mut staged =
            NamedTempFile::new_in(&self.directory).map_err(|_| CoreError::SecureStorage)?;
        staged
            .write_all(value.as_bytes())
            .map_err(|_| CoreError::SecureStorage)?;
        staged
            .as_file()
            .sync_all()
            .map_err(|_| CoreError::SecureStorage)?;
        staged
            .persist(self.directory.join(SESSION_FILE))
            .map_err(|_| CoreError::SecureStorage)?;
        Ok(())
    }
}

fn missing_as_none<T>(result: io::Result<T>) -> Result<Option<T>, CoreError> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(CoreError::SecureStorage),
    }
}

#[cfg(unix)]
fn private(metadata: &Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o077 == 0
}

#[cfg(windows)]
fn private(metadata: &Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // The file inherits the profile's ACL. Reject junctions and other reparse points.
    const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
    metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0
}

#[cfg(target_os = "macos")]
mod legacy {
    use super::CoreError;
    use security_framework::passwords::get_generic_password;

    pub(super) fn load(allow_interaction: bool) -> Result<Option<String>, CoreError> {
        // The file-based Keychain can prompt even in a non-interactive lookup.
        if !allow_interaction {
            return Ok(None);
        }
        match get_generic_password("cn.tzy.bilimusic.desktop.bilibili", "default") {
            Ok(value) => String::from_utf8(value)
                .map(Some)
                .map_err(|_| CoreError::SecureStorage),
            Err(error) if error.code() == -25300 => Ok(None),
            Err(_) => Err(CoreError::SecureStorage),
        }
    }
}

#[cfg(target_os = "windows")]
mod legacy {
    use super::CoreError;
    use std::{ptr, slice};
    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW},
    };

    fn target() -> Vec<u16> {
        "cn.tzy.bilimusic.desktop.bilibili"
            .encode_utf16()
            .chain([0])
            .collect()
    }

    pub(super) fn load(_: bool) -> Result<Option<String>, CoreError> {
        let target = target();
        let mut credential = ptr::null_mut();
        // CredReadW allocates the credential and its blob as one buffer.
        unsafe {
            if CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut credential) == 0 {
                return if GetLastError() == ERROR_NOT_FOUND {
                    Ok(None)
                } else {
                    Err(CoreError::SecureStorage)
                };
            }
            let size = (*credential).CredentialBlobSize as usize;
            let blob = (*credential).CredentialBlob;
            let result = if size == 0 || blob.is_null() {
                Err(CoreError::SecureStorage)
            } else {
                std::str::from_utf8(slice::from_raw_parts(blob, size))
                    .map(|value| Some(value.to_owned()))
                    .map_err(|_| CoreError::SecureStorage)
            };
            CredFree(credential.cast());
            result
        }
    }
}

#[cfg(target_os = "linux")]
mod legacy {
    use super::CoreError;
    use std::{
        process::{Child, Command, Output, Stdio},
        thread,
        time::{Duration, Instant},
    };

    const REQUEST_TIMEOUT: Duration = Duration::from_secs(8);
    const ATTRIBUTES: &[&str] = &[
        "application",
        "cn.tzy.bilimusic.desktop",
        "account",
        "bilibili",
    ];

    fn command() -> Command {
        let mut command = Command::new("secret-tool");
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        command
    }

    fn collect(mut child: Child) -> Result<Output, CoreError> {
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(_)) => {
                    return child
                        .wait_with_output()
                        .map_err(|_| CoreError::SecureStorage);
                }
                Ok(None) if started.elapsed() < REQUEST_TIMEOUT => {
                    thread::sleep(Duration::from_millis(25));
                }
                _ => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(CoreError::SecureStorage);
                }
            }
        }
    }

    pub(super) fn load(allow_interaction: bool) -> Result<Option<String>, CoreError> {
        let operation = if allow_interaction {
            "lookup"
        } else {
            "search"
        };
        let output = collect(
            command()
                .arg(operation)
                .args(ATTRIBUTES)
                .spawn()
                .map_err(|_| CoreError::SecureStorage)?,
        )?;
        if output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty() {
            return Ok(None);
        }
        if !output.status.success() || output.stdout.len() > 16_384 {
            return Err(CoreError::SecureStorage);
        }
        let text = String::from_utf8(output.stdout).map_err(|_| CoreError::SecureStorage)?;
        if allow_interaction {
            return Ok(Some(text.trim_end_matches(['\r', '\n']).to_owned()));
        }
        // Without --unlock, secret-tool only returns accessible secrets.
        Ok(text
            .lines()
            .find_map(|line| line.strip_prefix("secret = "))
            .filter(|secret| !secret.is_empty())
            .map(str::to_owned))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saved_account_survives_restart_and_logout_retires_legacy_credentials() {
        let data = tempfile::tempdir().unwrap();
        let store = DesktopAccountStore::new(data.path());
        assert_eq!(store.load().unwrap(), None);
        store.store(Some("initial session")).unwrap();
        store.store(Some("updated session")).unwrap();

        let reopened = DesktopAccountStore::new(data.path());
        assert_eq!(reopened.load().unwrap().as_deref(), Some("updated session"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let file = reopened.directory.join(SESSION_FILE);
            assert_eq!(
                fs::metadata(&reopened.directory)
                    .unwrap()
                    .permissions()
                    .mode()
                    & 0o777,
                0o700
            );
            assert_eq!(
                fs::metadata(&file).unwrap().permissions().mode() & 0o777,
                0o600
            );
            fs::set_permissions(&file, fs::Permissions::from_mode(0o644)).unwrap();
            assert!(matches!(reopened.load(), Err(CoreError::SecureStorage)));
        }
        reopened.store(None).unwrap();
        assert_eq!(reopened.load().unwrap(), None);
        assert_eq!(reopened.load_legacy(true).unwrap(), None);
    }
}
