use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use serde::{Serialize, de::DeserializeOwned};

use crate::CoreError;
use crate::lan_library::LanLibrary;
use crate::model::Request;
use crate::session::Session;

pub(crate) struct Storage(Connection);

impl Storage {
    pub(crate) fn open(directory: &Path) -> Result<Self, CoreError> {
        std::fs::create_dir_all(directory)?;
        let mut conn = Connection::open(directory.join("library.sqlite3"))?;
        conn.busy_timeout(Duration::from_secs(3))?;
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |row| row.get(0))?;
        match version {
            0 => {
                tx.execute_batch(
                    "CREATE TABLE library_state (
                       slot INTEGER PRIMARY KEY CHECK (slot = 1),
                       content TEXT NOT NULL,
                       position_ms INTEGER NOT NULL
                     );",
                )?;
                tx.execute(
                    "INSERT INTO library_state VALUES (1, ?1, 0)",
                    [serde_json::to_string(&Session::default())?],
                )?;
                tx.pragma_update(None, "user_version", 1)?;
            }
            1 => {}
            _ => return Err(CoreError::NewerDatabase),
        }
        tx.execute_batch(
            "CREATE TABLE IF NOT EXISTS lan_sync (
               key TEXT PRIMARY KEY,
               value TEXT NOT NULL
             );",
        )?;
        if version == 1 {
            let mut state = read_state(&tx)?;
            if state.deduplicate_queue() {
                tx.execute(
                    "UPDATE library_state SET content = ?1 WHERE slot = 1",
                    [serde_json::to_string(&state)?],
                )?;
            }
        }
        tx.commit()?;
        Ok(Self(conn))
    }

    pub(crate) fn snapshot(&self) -> Result<Session, CoreError> {
        read_state(&self.0)
    }

    pub(crate) fn lan_get<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>, CoreError> {
        let content: Option<String> = self
            .0
            .query_row("SELECT value FROM lan_sync WHERE key = ?1", [key], |row| {
                row.get(0)
            })
            .optional()?;
        content
            .map(|value| serde_json::from_str(&value).map_err(CoreError::from))
            .transpose()
    }

    pub(crate) fn lan_has(&self, key: &str) -> Result<bool, CoreError> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM lan_sync WHERE key = ?1)",
            [key],
            |row| row.get(0),
        )?)
    }

    pub(crate) fn lan_set(&self, key: &str, value: &impl Serialize) -> Result<(), CoreError> {
        write_lan(&self.0, key, &serde_json::to_string(value)?)
    }

    pub(crate) fn lan_remove(&self, key: &str) -> Result<(), CoreError> {
        self.0
            .execute("DELETE FROM lan_sync WHERE key = ?1", [key])?;
        Ok(())
    }

    pub(crate) fn lan_merge(
        &mut self,
        peer: &LanLibrary,
        base: &LanLibrary,
        settings: (&str, &impl Serialize),
        max_library_size: Option<usize>,
    ) -> Result<(LanLibrary, bool), CoreError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut session = read_state(&tx)?;
        let local = session.lan_library();
        let merged = local.merge(peer, base);
        // Both copies must fit in the next two-way exchange.
        if let Some(limit) = max_library_size
            && serde_json::to_vec(&merged)?.len() > limit
        {
            return Err(CoreError::LanSize);
        }
        let changed = merged != local;
        if changed {
            session.apply_lan_library(merged.clone());
            tx.execute(
                "UPDATE library_state SET content = ?1 WHERE slot = 1",
                [serde_json::to_string(&session)?],
            )?;
        }
        write_lan(&tx, settings.0, &serde_json::to_string(settings.1)?)?;
        tx.commit()?;
        Ok((merged, changed))
    }

    pub(crate) fn apply(&mut self, request: Request) -> Result<Session, CoreError> {
        let tx = self
            .0
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut state = read_state(&tx)?;
        let progress_only = matches!(request, Request::Progress { .. });
        let old_position = state.position_ms();
        state.apply(request)?;
        if !progress_only {
            tx.execute(
                "UPDATE library_state SET content = ?1, position_ms = ?2 WHERE slot = 1",
                rusqlite::params![serde_json::to_string(&state)?, state.position_ms()],
            )?;
        } else if old_position != state.position_ms() {
            tx.execute(
                "UPDATE library_state SET position_ms = ?1 WHERE slot = 1",
                [state.position_ms()],
            )?;
        }
        tx.commit()?;
        Ok(state)
    }
}

fn write_lan(conn: &Connection, key: &str, value: &str) -> Result<(), CoreError> {
    conn.execute(
        "INSERT INTO lan_sync (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        rusqlite::params![key, value],
    )?;
    Ok(())
}

fn read_state(conn: &Connection) -> Result<Session, CoreError> {
    let (content, position): (String, i64) = conn.query_row(
        "SELECT content, position_ms FROM library_state WHERE slot = 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let mut state: Session = serde_json::from_str(&content)?;
    state.restore_position(position);
    Ok(state)
}
