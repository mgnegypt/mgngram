// SQLite storage with the exact schema and version Kurigram uses, so a
// `.session` file written by either library opens in the other.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};

use super::{PeerRecord, SessionData, Storage, StorageError, UpdateState, validate_session};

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

CREATE TRIGGER trg_peers_last_update_on
    AFTER UPDATE
    ON peers
BEGIN
    UPDATE peers
    SET last_update_on = CAST(STRFTIME('%s', 'now') AS INTEGER)
    WHERE id = NEW.id;
END;
";

/// Username cache lifetime, matching Kurigram's `USERNAME_TTL`.
pub const USERNAME_TTL: i64 = 8 * 60 * 60;

const TEST_DC: &[(i32, &str)] = &[
    (1, "149.154.175.10"),
    (2, "149.154.167.40"),
    (3, "149.154.175.117"),
];
const PROD_DC: &[(i32, &str)] = &[
    (1, "149.154.175.53"),
    (2, "149.154.167.51"),
    (3, "149.154.175.100"),
    (4, "149.154.167.91"),
    (5, "91.108.56.130"),
    (203, "91.105.192.100"),
];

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

    fn conn_mut(&mut self) -> Result<&mut Connection, StorageError> {
        self.conn
            .as_mut()
            .ok_or_else(|| StorageError::Engine("storage is not open".to_string()))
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

fn migrate(conn: &mut Connection, mut version: i64) -> Result<(), StorageError> {
    if version < VERSION {
        let tx = conn.transaction().map_err(|error| engine(&error))?;
        if version == 1 {
            tx.execute("DELETE FROM peers", [])
                .map_err(|error| engine(&error))?;
            version += 1;
        }
        if version == 2 {
            tx.execute("ALTER TABLE sessions ADD api_id INTEGER", [])
                .map_err(|error| engine(&error))?;
            version += 1;
        }
        if version == 3 {
            tx.execute_batch(
                "CREATE TABLE usernames (id INTEGER, username TEXT, \
                     FOREIGN KEY (id) REFERENCES peers(id)); \
                     CREATE INDEX idx_usernames_username ON usernames (username);",
            )
            .map_err(|error| engine(&error))?;
            version += 1;
        }
        if version == 4 {
            tx.execute_batch(
                "CREATE TABLE update_state (id INTEGER PRIMARY KEY, \
                     pts INTEGER, qts INTEGER, date INTEGER, seq INTEGER);",
            )
            .map_err(|error| engine(&error))?;
            version += 1;
        }
        if version == 5 {
            tx.execute("CREATE INDEX idx_usernames_id ON usernames (id)", [])
                .map_err(|error| engine(&error))?;
            version += 1;
        }
        if version == 6 {
            let (dc_id, test_mode): (Option<i32>, Option<i64>) = tx
                .query_row("SELECT dc_id, test_mode FROM sessions LIMIT 1", [], |row| {
                    Ok((row.get(0)?, row.get(1)?))
                })
                .optional()
                .map_err(|error| engine(&error))?
                .unwrap_or((None, None));
            let dc_id = dc_id.unwrap_or(2);
            let (address, port) = if test_mode.unwrap_or(0) != 0 {
                (
                    TEST_DC
                        .iter()
                        .find(|(id, _)| *id == dc_id)
                        .map_or("149.154.167.40", |(_, address)| *address),
                    80,
                )
            } else {
                (
                    PROD_DC
                        .iter()
                        .find(|(id, _)| *id == dc_id)
                        .map_or("149.154.167.51", |(_, address)| *address),
                    443,
                )
            };
            tx.execute("ALTER TABLE sessions ADD server_address TEXT", [])
                .map_err(|error| engine(&error))?;
            tx.execute("ALTER TABLE sessions ADD port INTEGER", [])
                .map_err(|error| engine(&error))?;
            tx.execute("UPDATE sessions SET server_address = ?", params![address])
                .map_err(|error| engine(&error))?;
            tx.execute("UPDATE sessions SET port = ?", params![port])
                .map_err(|error| engine(&error))?;
            version += 1;
        }
        tx.execute("UPDATE version SET number = ?", params![version])
            .map_err(|error| engine(&error))?;
        tx.commit().map_err(|error| engine(&error))?;
    }
    Ok(())
}

fn table_names(conn: &Connection) -> Result<Vec<String>, StorageError> {
    let mut stmt = conn
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table'")
        .map_err(|error| engine(&error))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(|error| engine(&error))?;
    let mut names = Vec::new();
    for row in rows {
        names.push(row.map_err(|error| engine(&error))?);
    }
    Ok(names)
}

impl Storage for SqliteStorage {
    fn open(&mut self) -> Result<(), StorageError> {
        let mut conn = if self.path.as_os_str() == ":memory:" {
            Connection::open_in_memory().map_err(|error| engine(&error))?
        } else {
            // The file holds the unencrypted auth key: create it
            // 0o600 before SQLite ever opens it, and tighten an
            // existing loose file before reading, so there is no
            // window where it sits world-readable (issue #23).
            #[cfg(unix)]
            {
                use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
                match std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o600)
                    .open(&self.path)
                {
                    Ok(_file) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        std::fs::set_permissions(
                            &self.path,
                            std::fs::Permissions::from_mode(0o600),
                        )
                        .map_err(|error| StorageError::Engine(error.to_string()))?;
                    }
                    Err(error) => {
                        return Err(StorageError::Engine(error.to_string()));
                    }
                }
            }
            Connection::open(&self.path).map_err(|error| engine(&error))?
        };
        // Concurrent access waits instead of failing at once with
        // SQLITE_BUSY (issue #23).
        conn.busy_timeout(std::time::Duration::from_secs(5))
            .map_err(|error| engine(&error))?;
        let tables = table_names(&conn)?;
        if tables.is_empty() {
            // Fresh file: create the whole schema atomically, so a crash
            // cannot leave a half-created session that looks openable.
            let tx = conn.transaction().map_err(|error| engine(&error))?;
            tx.execute_batch(SCHEMA).map_err(|error| engine(&error))?;
            tx.execute("INSERT INTO version VALUES (?)", params![VERSION])
                .map_err(|error| engine(&error))?;
            // Kurigram initializes a fresh session on DC 2.
            tx.execute(
                "INSERT INTO sessions (dc_id, server_address, port, api_id, test_mode, auth_key, date, user_id, is_bot) VALUES (2, '149.154.167.51', 443, NULL, NULL, NULL, 0, NULL, NULL)",
                [],
            )
            .map_err(|error| engine(&error))?;
            tx.commit().map_err(|error| engine(&error))?;
        } else {
            // Existing file: migrate older Kurigram schemas (versions
            // 1..6) exactly like Kurigram's `update()`, then trust nothing:
            // the version must end at ours and every required table must
            // be present, or the file is refused, never silently adopted.
            if !tables.iter().any(|name| name == "version") {
                return Err(StorageError::Engine(
                    "session file is missing the version table".to_string(),
                ));
            }
            let version: i64 = conn
                .query_row("SELECT number FROM version LIMIT 1", [], |row| {
                    row.get::<_, i64>(0)
                })
                .optional()
                .map_err(|error| engine(&error))?
                .ok_or_else(|| {
                    StorageError::Engine("session file has no version row".to_string())
                })?;
            if !(1..=VERSION).contains(&version) {
                return Err(StorageError::Engine(format!(
                    "session file version {version}, expected 1..={VERSION}"
                )));
            }
            migrate(&mut conn, version)?;
            // Files created by earlier mgngram builds lack the trigger
            // Kurigram's schema carries; add it without touching data.
            conn.execute_batch(
                "CREATE TRIGGER IF NOT EXISTS trg_peers_last_update_on \
                 AFTER UPDATE ON peers BEGIN \
                 UPDATE peers SET last_update_on = CAST(STRFTIME('%s', 'now') AS INTEGER) \
                 WHERE id = NEW.id; END;",
            )
            .map_err(|error| engine(&error))?;
            let tables = table_names(&conn)?;
            for required in ["sessions", "peers", "usernames", "update_state", "version"] {
                if !tables.iter().any(|name| name == required) {
                    return Err(StorageError::Engine(format!(
                        "session file is missing the {required} table"
                    )));
                }
            }
        }
        #[cfg(unix)]
        if self.path.as_os_str() != ":memory:" {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600))
                .map_err(|error| StorageError::Engine(error.to_string()))?;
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
        if self.path.as_os_str() != ":memory:" {
            // Remove the database and every SQLite sidecar: a leftover
            // -wal or -journal can still contain the auth key.
            for suffix in ["", "-wal", "-shm", "-journal"] {
                let mut candidate = self.path.clone().into_os_string();
                candidate.push(suffix);
                let candidate = PathBuf::from(candidate);
                if candidate.exists() {
                    std::fs::remove_file(&candidate)
                        .map_err(|error| StorageError::Engine(error.to_string()))?;
                }
            }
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
        validate_session(data)?;
        let tx = self
            .conn_mut()?
            .transaction()
            .map_err(|error| engine(&error))?;
        tx.execute("DELETE FROM sessions", [])
            .map_err(|error| engine(&error))?;
        tx.execute(
            "INSERT INTO sessions (dc_id, server_address, port, api_id, test_mode, auth_key, date, user_id, is_bot) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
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
        tx.commit().map_err(|error| engine(&error))?;
        Ok(())
    }

    fn update_peers(&mut self, peers: &[PeerRecord]) -> Result<(), StorageError> {
        let tx = self
            .conn_mut()?
            .transaction()
            .map_err(|error| engine(&error))?;
        for peer in peers {
            tx.execute(
                "INSERT OR REPLACE INTO peers (id, access_hash, type, phone_number) VALUES (?, ?, ?, ?)",
                params![peer.id, peer.access_hash, peer.peer_type, peer.phone_number],
            )
            .map_err(|error| engine(&error))?;
            tx.execute("DELETE FROM usernames WHERE id = ?", params![peer.id])
                .map_err(|error| engine(&error))?;
            for username in &peer.usernames {
                tx.execute(
                    "INSERT INTO usernames VALUES (?, ?)",
                    params![peer.id, username],
                )
                .map_err(|error| engine(&error))?;
            }
        }
        tx.commit().map_err(|error| engine(&error))?;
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
        let row = self
            .conn()?
            .query_row(
                "SELECT p.id, p.last_update_on FROM peers p \
                 JOIN usernames u ON p.id = u.id \
                 WHERE LOWER(u.username) = LOWER(?) \
                 ORDER BY p.last_update_on DESC LIMIT 1",
                params![wanted],
                |row| Ok((row.get::<_, i64>(0)?, row.get::<_, i64>(1)?)),
            )
            .optional()
            .map_err(|error| engine(&error))?;
        match row {
            Some((id, last_update_on)) => {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |duration| {
                        i64::try_from(duration.as_secs()).unwrap_or(i64::MAX)
                    });
                if (now - last_update_on).abs() > USERNAME_TTL {
                    return Ok(None);
                }
                self.get_peer_by_id(id)
            }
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
        let tx = self
            .conn_mut()?
            .transaction()
            .map_err(|error| engine(&error))?;
        for state in states {
            tx.execute(
                "INSERT INTO update_state (id, pts, qts, date, seq) VALUES (?, ?, ?, ?, ?) \
                 ON CONFLICT(id) DO UPDATE SET \
                 pts = COALESCE(excluded.pts, update_state.pts), \
                 qts = COALESCE(excluded.qts, update_state.qts), \
                 date = COALESCE(excluded.date, update_state.date), \
                 seq = COALESCE(excluded.seq, update_state.seq)",
                params![state.id, state.pts, state.qts, state.date, state.seq],
            )
            .map_err(|error| engine(&error))?;
        }
        tx.commit().map_err(|error| engine(&error))?;
        Ok(())
    }

    fn delete_update_states(&mut self, ids: &[i64]) -> Result<(), StorageError> {
        let tx = self
            .conn_mut()?
            .transaction()
            .map_err(|error| engine(&error))?;
        for id in ids {
            tx.execute("DELETE FROM update_state WHERE id = ?", params![id])
                .map_err(|error| engine(&error))?;
        }
        tx.commit().map_err(|error| engine(&error))?;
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

    #[test]
    fn open_waits_out_a_concurrent_writer_and_tightens_permissions() {
        let path = temp_session_path("busy");
        let _ = std::fs::remove_file(&path);
        // Another connection holds an exclusive write lock briefly;
        // open must wait (busy_timeout), not fail at once.
        {
            let mut seed = SqliteStorage::new(&path);
            seed.open().unwrap();
            seed.close().unwrap();
        }
        let locker = Connection::open(&path).unwrap();
        locker.execute_batch("BEGIN EXCLUSIVE").unwrap();
        let releaser = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(300));
            locker.execute_batch("ROLLBACK").unwrap();
        });
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        releaser.join().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        storage.close().unwrap();
        let _ = std::fs::remove_file(&path);
    }

    fn temp_session_path(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!("mgngram-test-{}-{tag}.session", std::process::id()))
    }

    #[test]
    fn open_validates_version_and_schema() {
        // Wrong version is refused.
        let path = temp_session_path("version");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(SCHEMA).unwrap();
            conn.execute("INSERT INTO version VALUES (99)", []).unwrap();
        }
        let mut storage = SqliteStorage::new(&path);
        assert!(storage.open().is_err());
        let _ = std::fs::remove_file(&path);

        // A file with tables but no version table is refused, not adopted.
        let path = temp_session_path("schema");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE sessions (dc_id INTEGER)")
                .unwrap();
        }
        let mut storage = SqliteStorage::new(&path);
        assert!(storage.open().is_err());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn delete_removes_sidecars_and_file_is_restricted() {
        let path = temp_session_path("delete");
        let _ = std::fs::remove_file(&path);
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = path.clone().into_os_string();
            sidecar.push(suffix);
            std::fs::write(PathBuf::from(sidecar), b"secret").unwrap();
        }
        storage.delete().unwrap();
        assert!(!path.exists());
        for suffix in ["-wal", "-shm", "-journal"] {
            let mut sidecar = path.clone().into_os_string();
            sidecar.push(suffix);
            assert!(!PathBuf::from(sidecar).exists(), "{suffix} left behind");
        }
    }

    #[test]
    fn invalid_session_is_refused_by_sqlite() {
        let mut storage = SqliteStorage::in_memory();
        storage.open().unwrap();
        let data = SessionData {
            dc_id: Some(0),
            ..SessionData::default()
        };
        assert!(storage.set_session(&data).is_err());
    }
    #[test]
    fn older_schema_migrates_and_fresh_defaults_to_dc2() {
        // Version 6 file: sessions without server_address/port.
        let path = temp_session_path("migrate6");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (dc_id INTEGER PRIMARY KEY, api_id INTEGER, \
                 test_mode INTEGER, auth_key BLOB, date INTEGER NOT NULL, \
                 user_id INTEGER, is_bot INTEGER); \
                 CREATE TABLE peers (id INTEGER PRIMARY KEY, access_hash INTEGER, \
                 type TEXT NOT NULL, phone_number TEXT, \
                 last_update_on INTEGER NOT NULL DEFAULT 0); \
                 CREATE TABLE usernames (id INTEGER, username TEXT); \
                 CREATE TABLE update_state (id INTEGER PRIMARY KEY, pts INTEGER, \
                 qts INTEGER, date INTEGER, seq INTEGER); \
                 CREATE TABLE version (number INTEGER PRIMARY KEY); \
                 INSERT INTO version VALUES (6); \
                 INSERT INTO sessions VALUES (4, 123, 0, NULL, 0, 42, 0);",
            )
            .unwrap();
        }
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        let session = storage.session().unwrap();
        assert_eq!(session.dc_id, Some(4));
        assert_eq!(session.server_address.as_deref(), Some("149.154.167.91"));
        assert_eq!(session.port, Some(443));
        assert_eq!(session.user_id, Some(42));
        storage.close().unwrap();
        let _ = std::fs::remove_file(&path);

        let mut fresh = SqliteStorage::in_memory();
        fresh.open().unwrap();
        let session = fresh.session().unwrap();
        assert_eq!(session.dc_id, Some(2));
        assert_eq!(session.server_address.as_deref(), Some("149.154.167.51"));
        assert_eq!(session.port, Some(443));
    }

    #[test]
    fn partial_update_state_merges_and_username_expires() {
        let mut storage = SqliteStorage::in_memory();
        storage.open().unwrap();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(10),
                qts: Some(3),
                date: Some(100),
                seq: Some(5),
            }])
            .unwrap();
        storage
            .set_update_states(&[UpdateState {
                id: 0,
                pts: Some(11),
                ..UpdateState::default()
            }])
            .unwrap();
        let state = storage.get_update_states(None).unwrap()[0];
        assert_eq!(state.pts, Some(11));
        assert_eq!(state.qts, Some(3));
        assert_eq!(state.seq, Some(5));

        let path = temp_session_path("ttl");
        let _ = std::fs::remove_file(&path);
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        storage
            .update_peers(&[PeerRecord {
                id: 42,
                access_hash: 1,
                peer_type: "user".to_string(),
                phone_number: None,
                usernames: vec!["someone".to_string()],
            }])
            .unwrap();
        assert!(storage.get_peer_by_username("someone").unwrap().is_some());
        storage.close().unwrap();
        {
            let conn = Connection::open(&path).unwrap();
            // The last_update_on trigger would refresh the timestamp on
            // update; drop it to simulate time passing.
            conn.execute_batch("DROP TRIGGER trg_peers_last_update_on")
                .unwrap();
            conn.execute(
                "UPDATE peers SET last_update_on = CAST(STRFTIME('%s', 'now') AS INTEGER) - ?",
                params![USERNAME_TTL + 60],
            )
            .unwrap();
        }
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        assert!(storage.get_peer_by_username("someone").unwrap().is_none());
        storage.close().unwrap();
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn migrated_session_write_roundtrips() {
        // Version 6 column order differs from fresh; writing after the
        // migration must land every field in its own column.
        let path = temp_session_path("migrate6-write");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE sessions (dc_id INTEGER PRIMARY KEY, api_id INTEGER, \
                 test_mode INTEGER, auth_key BLOB, date INTEGER NOT NULL, \
                 user_id INTEGER, is_bot INTEGER); \
                 CREATE TABLE peers (id INTEGER PRIMARY KEY, access_hash INTEGER, \
                 type TEXT NOT NULL, phone_number TEXT, \
                 last_update_on INTEGER NOT NULL DEFAULT 0); \
                 CREATE TABLE usernames (id INTEGER, username TEXT); \
                 CREATE TABLE update_state (id INTEGER PRIMARY KEY, pts INTEGER, \
                 qts INTEGER, date INTEGER, seq INTEGER); \
                 CREATE TABLE version (number INTEGER PRIMARY KEY); \
                 INSERT INTO version VALUES (6); \
                 INSERT INTO sessions VALUES (4, 123, 0, NULL, 0, 42, 0);",
            )
            .unwrap();
        }
        let mut storage = SqliteStorage::new(&path);
        storage.open().unwrap();
        let data = SessionData {
            dc_id: Some(4),
            server_address: Some("149.154.167.91".to_string()),
            port: Some(443),
            api_id: Some(999),
            test_mode: Some(false),
            auth_key: Some(vec![8u8; 256]),
            date: Some(1_700_000_000),
            user_id: Some(4242),
            is_bot: Some(true),
        };
        storage.set_session(&data).unwrap();
        assert_eq!(storage.session().unwrap(), data);
        storage.close().unwrap();
        let _ = std::fs::remove_file(&path);
    }
}
