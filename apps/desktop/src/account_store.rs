use bilimusic_core::{AccountStore, CoreError};

pub(crate) struct SystemAccountStore;

impl AccountStore for SystemAccountStore {
    fn load(&self) -> Result<Option<String>, CoreError> {
        native::load()
    }

    fn store(&self, value: Option<&str>) -> Result<(), CoreError> {
        native::store(value)
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::CoreError;
    use security_framework::os::macos::keychain::SecKeychain;
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password, generic_password, set_generic_password,
    };
    use std::sync::Mutex;

    const SERVICE: &str = "cn.tzy.bilimusic.desktop.bilibili";
    const ACCOUNT: &str = "default";
    const ITEM_NOT_FOUND: i32 = -25300; // errSecItemNotFound
    static KEYCHAIN: Mutex<()> = Mutex::new(());

    pub(super) fn load() -> Result<Option<String>, CoreError> {
        without_keychain_prompt(|| {
            match generic_password(PasswordOptions::new_generic_password(SERVICE, ACCOUNT)) {
                Ok(bytes) => String::from_utf8(bytes)
                    .map(Some)
                    .map_err(|_| CoreError::SecureStorage),
                Err(error) if error.code() == ITEM_NOT_FOUND => Ok(None),
                Err(_) => Err(CoreError::SecureStorage),
            }
        })
    }

    fn without_keychain_prompt<T>(
        read: impl FnOnce() -> Result<T, CoreError>,
    ) -> Result<T, CoreError> {
        // The file-based macOS keychain uses a process-wide interaction setting.
        // Serialize reads with writes and restore the previous setting on exit.
        let _keychain = KEYCHAIN.lock().map_err(|_| CoreError::SecureStorage)?;
        let _interaction = if SecKeychain::user_interaction_allowed()
            .map_err(|_| CoreError::SecureStorage)?
        {
            Some(SecKeychain::disable_user_interaction().map_err(|_| CoreError::SecureStorage)?)
        } else {
            None
        };
        read()
    }

    pub(super) fn store(value: Option<&str>) -> Result<(), CoreError> {
        let _keychain = KEYCHAIN.lock().map_err(|_| CoreError::SecureStorage)?;
        match value {
            Some(value) => set_generic_password(SERVICE, ACCOUNT, value.as_bytes())
                .map_err(|_| CoreError::SecureStorage),
            None => match delete_generic_password(SERVICE, ACCOUNT) {
                Ok(()) => Ok(()),
                Err(error) if error.code() == ITEM_NOT_FOUND => Ok(()),
                Err(_) => Err(CoreError::SecureStorage),
            },
        }
    }

    #[cfg(test)]
    #[test]
    fn background_keychain_reads_disable_interaction_and_restore_it_after_an_error() {
        let originally_allowed = SecKeychain::user_interaction_allowed().unwrap();
        let result = without_keychain_prompt(|| {
            assert!(!SecKeychain::user_interaction_allowed().unwrap());
            Err::<(), _>(CoreError::SecureStorage)
        });

        assert!(matches!(result, Err(CoreError::SecureStorage)));
        assert_eq!(
            SecKeychain::user_interaction_allowed().unwrap(),
            originally_allowed
        );
    }
}

#[cfg(target_os = "windows")]
mod native {
    use super::CoreError;
    use std::{iter, ptr, slice};
    use windows_sys::Win32::{
        Foundation::{ERROR_NOT_FOUND, GetLastError},
        Security::Credentials::{
            CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
            CREDENTIALW, CredDeleteW, CredFree, CredReadW, CredWriteW,
        },
    };

    fn target() -> Vec<u16> {
        "cn.tzy.bilimusic.desktop.bilibili"
            .encode_utf16()
            .chain(iter::once(0))
            .collect()
    }

    pub(super) fn load() -> Result<Option<String>, CoreError> {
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

    pub(super) fn store(value: Option<&str>) -> Result<(), CoreError> {
        let mut target = target();
        let Some(value) = value else {
            return unsafe {
                if CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) != 0
                    || GetLastError() == ERROR_NOT_FOUND
                {
                    Ok(())
                } else {
                    Err(CoreError::SecureStorage)
                }
            };
        };

        if value.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(CoreError::SecureStorage);
        }
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: target.as_mut_ptr(),
            CredentialBlobSize: value.len() as u32,
            CredentialBlob: value.as_ptr().cast_mut(),
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // CredWriteW reads the descriptor and the blob synchronously.
        if unsafe { CredWriteW(&credential, 0) } == 0 {
            return Err(CoreError::SecureStorage);
        }
        Ok(())
    }
}

#[cfg(target_os = "linux")]
mod native {
    use super::CoreError;
    use std::{
        io::Write,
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

    fn not_found(output: &Output) -> bool {
        output.status.code() == Some(1) && output.stdout.is_empty() && output.stderr.is_empty()
    }

    pub(super) fn load() -> Result<Option<String>, CoreError> {
        let child = command()
            .arg("lookup")
            .args(ATTRIBUTES)
            .spawn()
            .map_err(|_| CoreError::SecureStorage)?;
        let output = collect(child)?;
        if not_found(&output) {
            return Ok(None);
        }
        if !output.status.success() {
            return Err(CoreError::SecureStorage);
        }
        String::from_utf8(output.stdout)
            .map(|value| Some(value.trim_end_matches(['\r', '\n']).to_owned()))
            .map_err(|_| CoreError::SecureStorage)
    }

    pub(super) fn store(value: Option<&str>) -> Result<(), CoreError> {
        let Some(value) = value else {
            let child = command()
                .arg("clear")
                .args(ATTRIBUTES)
                .spawn()
                .map_err(|_| CoreError::SecureStorage)?;
            let output = collect(child)?;
            return if output.status.success() || not_found(&output) {
                Ok(())
            } else {
                Err(CoreError::SecureStorage)
            };
        };
        let mut child = command()
            .args(["store", "--label=BiliMusic Bilibili account"])
            .args(ATTRIBUTES)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| CoreError::SecureStorage)?;
        let mut stdin = child.stdin.take().expect("secret-tool stdin was piped");
        thread::scope(|scope| {
            let writer = scope.spawn(move || stdin.write_all(value.as_bytes()));
            let result = collect(child);
            let written = writer.join().map_err(|_| CoreError::SecureStorage)?;
            if !result?.status.success() || written.is_err() {
                return Err(CoreError::SecureStorage);
            }
            Ok(())
        })
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
mod native {
    use super::CoreError;

    pub(super) fn load() -> Result<Option<String>, CoreError> {
        Err(CoreError::SecureStorage)
    }

    pub(super) fn store(_: Option<&str>) -> Result<(), CoreError> {
        Err(CoreError::SecureStorage)
    }
}
