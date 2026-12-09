use std::path::Path;
use std::time::Duration;

use rusqlite::{Connection, TransactionBehavior};

use crate::CoreError;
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
        tx.commit()?;
        Ok(Self(conn))
    }

    pub(crate) fn snapshot(&self) -> Result<Session, CoreError> {
        read_state(&self.0)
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
