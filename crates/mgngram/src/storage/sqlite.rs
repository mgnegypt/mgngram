// SQLite storage with the exact schema and version Kurigram uses, so a
// `.session` file written by either library opens in the other.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use super::{PeerRecord, SessionData, Storage, StorageError, UpdateState};

/// Schema version, matching Kurigram's `SQLiteStorage.VERSION`.
pub const VERSION: i64 = 7;

const SCHEMA: &str = "
CREATE TABLE sessions
(
    dc_id          INTEGER PRIMARY KEY,
    server_address TEXT,
    port           INTEGER,
    api_id         INTEGER,
    test_mode      INTEGER,
    auth_key       BLOB,
    date           INTEGER NOT NULL,
    user_id        INTEGER,
    is_bot         INTEGER
);

CREATE TABLE peers
(
    id             INTEGER PRIMARY KEY,
    access_hash    INTEGER,
    type           TEXT NOT NULL,
    phone_number   TEXT,
    last_update_on INTEGER NOT NULL DEFAULT (CAST(STRFTIME('%s', 'now') AS INTEGER))
);

CREATE TABLE usernames
(
    id       INTEGER,
    username TEXT,
    FOREIGN KEY (id) REFERENCES peers(id)
);

CREATE TABLE update_state
(
    id   INTEGER PRIMARY KEY,
    pts  INTEGER,
    qts  INTEGER,
    date INTEGER,
    seq  INTEGER
);

CREATE TABLE version
(
    number INTEGER PRIMARY KEY
);

CREATE INDEX idx_peers_id ON peers (id);
CREATE INDEX idx_peers_phone_number ON peers (phone_number);
CREATE INDEX idx_usernames_id ON usernames (id);
CREATE INDEX idx_usernames_username ON usernames (username);
";

fn engine(error: &rusqlite::Error) -> StorageError {
    StorageError::Engine(error.to_string())
}

/// SQLite-backed storage at a `.session` file path.
pub struct SqliteStorage {
    path: PathBuf,
    conn: Option<Connection>,
}

impl SqliteStorage {
    /// Creates storage for the given session file path. The file is created
    /// on [`Storage::open`] when it does not exist.
    #[must_use]
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
            conn: None,
        }
    }

    /// Creates storage over a private in-memory database (tests).
    #[must_use]
    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::from(":memory:"),
            conn: None,
        }
    }

    fn conn(&self) -> Result<&Connection, StorageError> {
        self.conn
            .as_ref()
            .ok_or_else(|| StorageError::Engine("storage is not open".to_string()))
    }

    fn usernames_of(&self, peer_id: i64) -> Result<Vec<String>, StorageError> {
        let mut stmt = self
            .conn()?
            .prepare("SELECT username FROM usernames WHERE id = ?")
            .map_err(|error| engine(&error))?;
        let rows = stmt
            .query_map(params![peer_id], |row| row.get::<_, String>(0))
            .map_err(|error| engine(&error))?;
        let mut names = Vec::new();
        for row in rows {
            names.push(row.map_err(|error| engine(&error))?);
        }
        Ok(names)
    }

    fn peer_from_row(
        &self,
        row: (i64, Option<i64>, String, Option<String>),
    ) -> Result<PeerRecord, StorageError> {
        Ok(PeerRecord {
            id: row.0,
            access_hash: row.1.unwrap_or(0),
            peer_type: row.2,
            phone_number: row.3,
            usernames: self.usernames_of(row.0)?,
        })
    }
}

impl Storage for SqliteStorage {
    fn open(&mut self) -> Result<(), StorageError> {
        let conn = if self.path.as_os_str() == ":memory:" {
            Connection::open_in_memory().map_err(|error| engine(&error))?
        } else {
            Connection::open(&self.path).map_err(|error| engine(&error))?
        };
        let has_version: bool = conn
            .query_row(
                "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'version'",
                [],
                |row| row.get::<_, i64>(0),
            )
            .map_err(|error| engine(&error))?
            > 0;
        if !has_version {
            conn.execute_batch(SCHEMA).map_err(|error| engine(&error))?;
            conn.execute("INSERT INTO version VALUES (?)", params![VERSION])
                .map_err(|error| engine(&error))?;
            conn.execute(
                "INSERT INTO sessions VALUES (NULL, NULL, NULL, NULL, NULL, NULL, 0, NULL, NULL)",
                [],
            )
            .map_err(|error| engine(&error))?;
        }
        self.conn = Some(conn);
        Ok(())
    }

    fn save(&mut self) -> Result<(), StorageError> {
        // SQLite writes through on every statement here; nothing is buffered.
        Ok(())
    }

    fn close(&mut self) -> Result<(), StorageError> {
        self.conn = None;
        Ok(())
    }

    fn delete(&mut self) -> Result<(), StorageError> {
        self.conn = None;
        if self.path.as_os_str() != ":memory:" && self.path.exists() {
            std::fs::remove_file(&self.path)
                .map_err(|error| StorageError::Engine(error.to_string()))?;
        }
        Ok(())
    }

    fn session(&self) -> Result<SessionData, StorageError> {
        let row = self
            .conn()?
            .query_row(
                "SELECT dc_id, server_address, port, api_id, test_mode, auth_key, date, user_id, is_bot FROM sessions LIMIT 1",
                [],
                |row| {
                    Ok((
                        row.get::<_, Option<i32>>(0)?,
                        row.get::<_, Option<String>>(1)?,
                        row.get::<_, Option<i32>>(2)?,
                        row.get::<_, Option<i32>>(3)?,
                        row.get::<_, Option<i64>>(4)?,
                        row.get::<_, Option<Vec<u8>>>(5)?,
                        row.get::<_, Option<i32>>(6)?,
                        row.get::<_, Option<i64>>(7)?,
                        row.get::<_, Option<i64>>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| engine(&error))?;
        Ok(match row {
            Some((
                dc_id,
                server_address,
                port,
                api_id,
                test_mode,
                auth_key,
                date,
                user_id,
                is_bot,
            )) => SessionData {
                dc_id,
                server_address,
                port,
                api_id,
                test_mode: test_mode.map(|value| value != 0),
                auth_key,
                date,
                user_id,
                is_bot: is_bot.map(|value| value != 0),
            },
            None => SessionData::default(),
        })
    }

    fn set_session(&mut self, data: &SessionData) -> Result<(), StorageError> {
        let conn = self.conn()?;
        conn.execute("DELETE FROM sessions", [])
            .map_err(|error| engine(&error))?;
        conn.execute(
            "INSERT INTO sessions VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                data.dc_id,
                data.server_address,
                data.port,
                data.api_id,
                data.test_mode.map(i64::from),
                data.auth_key,
                data.date.unwrap_or(0),
                data.user_id,
                data.is_bot.map(i64::from),
            ],
        )
        .map_err(|error| engine(&error))?;
        Ok(())
    }

    fn update_peers(&mut self, peers: &[PeerRecord]) -> Result<(), StorageError> {
        let conn = self.conn()?;
        for peer in peers {
            conn.execute(
                "INSERT OR REPLACE INTO peers (id, access_hash, type, phone_number) VALUES (?, ?, ?, ?)",
                params![peer.id, peer.access_hash, peer.peer_type, peer.phone_number],
            )
            .map_err(|error| engine(&error))?;
            conn.execute("DELETE FROM usernames WHERE id = ?", params![peer.id])
                .map_err(|error| engine(&error))?;
            for username in &peer.usernames {
                conn.execute(
                    "INSERT INTO usernames VALUES (?, ?)",
                    params![peer.id, username],
                )
                .map_err(|error| engine(&error))?;
            }
        }
        Ok(())
    }

    fn get_peer_by_id(&self, peer_id: i64) -> Result<Option<PeerRecord>, StorageError> {
        let row = self
            .conn()?
            .query_row(
                "SELECT id, access_hash, type, phone_number FROM peers WHERE id = ?",
                params![peer_id],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, Option<i64>>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, Option<String>>(3)?,
                    ))
                },
            )
            .optional()
            .map_err(|error| engine(&error))?;
        row.map(|row| self.peer_from_row(row)).transpose()
    }

    fn get_peer_by_username(&self, username: &str) -> Result<Option<PeerRecord>, StorageError> {
        let wanted = username.trim_start_matches('@');
        let id = self
            .conn()?
            .query_row(
                "SELECT id FROM usernames WHERE LOWER(username) = LOWER(?) LIMIT 1",
                params![wanted],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(|error| engine(&error))?;
        match id {
            Some(id) => self.get_peer_by_id(id),
            None => Ok(None),
        }
    }

    fn get_peer_by_phone_number(
        &self,
        phone_number: &str,
    ) -> Result<Option<PeerRecord>, StorageError> {
        let id = self
            .conn()?
            .query_row(
                "SELECT id FROM peers WHERE phone_number = ? LIMIT 1",
                params![phone_number],
                |row| row.get::<_, i64>(0),
            )
            .optional()
            .map_err(|error| engine(&error))?;
        match id {
            Some(id) => self.get_peer_by_id(id),
            None => Ok(None),
        }
    }

    fn get_update_states(&self, ids: Option<&[i64]>) -> Result<Vec<UpdateState>, StorageError> {
        let mut stmt = self
            .conn()?
            .prepare("SELECT id, pts, qts, date, seq FROM update_state ORDER BY id")
            .map_err(|error| engine(&error))?;
        let rows = stmt
            .query_map([], |row| {
                Ok(UpdateState {
                    id: row.get(0)?,
                    pts: row.get(1)?,
                    qts: row.get(2)?,
                    date: row.get(3)?,
                    seq: row.get(4)?,
                })
            })
            .map_err(|error| engine(&error))?;
        let mut states = Vec::new();
        for row in rows {
            let state = row.map_err(|error| engine(&error))?;
            if ids.is_none_or(|ids| ids.contains(&state.id)) {
                states.push(state);
            }
        }
        Ok(states)
    }

    fn set_update_states(&mut self, states: &[UpdateState]) -> Result<(), StorageError> {
        let conn = self.conn()?;
        for state in states {
            conn.execute(
                "INSERT OR REPLACE INTO update_state VALUES (?, ?, ?, ?, ?)",
                params![state.id, state.pts, state.qts, state.date, state.seq],
            )
            .map_err(|error| engine(&error))?;
        }
        Ok(())
    }

    fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
        let conn = self.conn()?;
        for id in ids {
            conn.execute("DELETE FROM update_state WHERE id = ?", params![id])
                .map_err(|error| engine(&error))?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sqlite_roundtrip() {
        let mut storage = SqliteStorage::in_memory();
        storage.open().unwrap();
        let data = SessionData {
            dc_id: Some(2),
            server_address: Some("149.154.167.51".to_string()),
            port: Some(443),
            api_id: Some(12345),
            test_mode: Some(false),
            auth_key: Some(vec![5u8; 256]),
            date: Some(1_700_000_000),
            user_id: Some(42),
            is_bot: Some(true),
        };
        storage.set_session(&data).unwrap();
        assert_eq!(storage.session().unwrap(), data);

        storage
            .update_peers(&[
                PeerRecord {
                    id: -1_000_000_001_234,
                    access_hash: 777,
                    peer_type: "supergroup".to_string(),
                    phone_number: None,
                    usernames: vec!["baladeno".to_string()],
                },
                PeerRecord {
                    id: 42,
                    access_hash: 111,
                    peer_type: "user".to_string(),
                    phone_number: Some("+201000000000".to_string()),
                    usernames: vec![],
                },
            ])
            .unwrap();
        let peer = storage.get_peer_by_username("BALADENO").unwrap().unwrap();
        assert_eq!(peer.access_hash, 777);
        assert_eq!(peer.usernames, vec!["baladeno".to_string()]);
        assert_eq!(
            storage
                .get_peer_by_phone_number("+201000000000")
                .unwrap()
                .unwrap()
                .id,
            42
        );

        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(100),
                qts: Some(2),
                date: Some(1_700_000_100),
                seq: Some(9),
            }])
            .unwrap();
        assert_eq!(storage.get_update_states(None).unwrap()[0].pts, Some(100));
        storage.delete_update_states(&[0]).unwrap();
        assert_eq!(storage.get_update_states(None).unwrap().len(), 0);
        storage.close().unwrap();
    }
}
