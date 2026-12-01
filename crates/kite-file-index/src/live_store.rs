//! Durable live-overlay state, committed together with the journal cursors.

use super::{invalid, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::Path;

const SHADOW_PAGE_BYTES: usize = 4096;

pub(super) struct Store {
    pub conn: Connection,
    previous_shadow: Vec<u8>,
}

impl Store {
    pub fn open(path: &Path, binding: &Value, shadow_bytes: usize) -> Result<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA cache_size = -8192;
             PRAGMA mmap_size = 0;
             PRAGMA temp_store = FILE;
             PRAGMA auto_vacuum = INCREMENTAL;
             PRAGMA journal_mode = WAL;
             PRAGMA synchronous = FULL;
             CREATE TABLE IF NOT EXISTS objects (
                 volume INTEGER NOT NULL,
                 frn BLOB NOT NULL,
                 is_dir INTEGER NOT NULL,
                 state TEXT NOT NULL,
                 PRIMARY KEY (volume, frn)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS prefixes (
                 volume INTEGER NOT NULL,
                 base BLOB NOT NULL,
                 current BLOB NOT NULL,
                 PRIMARY KEY (volume, base)
             ) WITHOUT ROWID;
             CREATE TABLE IF NOT EXISTS staging (
                 ordinal INTEGER PRIMARY KEY,
                 change TEXT NOT NULL
             );
             CREATE TABLE IF NOT EXISTS metadata (
                 key TEXT PRIMARY KEY,
                 value TEXT
             );
             CREATE TABLE IF NOT EXISTS shadow (
                 page INTEGER PRIMARY KEY,
                 data BLOB
             );
             CREATE TABLE IF NOT EXISTS counters (
                 name TEXT PRIMARY KEY,
                 value INTEGER NOT NULL CHECK(value >= 0)
             ) WITHOUT ROWID;",
        )?;
        let stored_binding: Option<String> = conn
            .query_row(
                "SELECT value FROM metadata WHERE key = 'binding'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(stored_binding) = stored_binding {
            if serde_json::from_str::<Value>(&stored_binding)? != *binding {
                return Err(
                    crate::NeedsRebuild("live overlay snapshot binding mismatch".into()).into(),
                );
            }
            let stored_bytes: String = conn.query_row(
                "SELECT value FROM metadata WHERE key = 'shadow_bytes'",
                [],
                |r| r.get(0),
            )?;
            if stored_bytes.parse::<usize>()? != shadow_bytes {
                return Err(invalid("live overlay shadow length mismatch").into());
            }
        } else {
            // Bind a new database before it can receive any overlay rows.
            conn.execute_batch("BEGIN IMMEDIATE")?;
            let nonempty: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM objects) OR EXISTS(SELECT 1 FROM prefixes)
                 OR EXISTS(SELECT 1 FROM shadow) OR EXISTS(SELECT 1 FROM staging)
                 OR EXISTS(SELECT 1 FROM metadata) OR EXISTS(SELECT 1 FROM counters)",
                [],
                |row| row.get(0),
            )?;
            if nonempty {
                conn.execute_batch("ROLLBACK")?;
                return Err(invalid("unbound live overlay contains existing state").into());
            }
            conn.execute(
                "INSERT INTO metadata (key, value) VALUES ('binding', ?1)",
                [serde_json::to_string(binding)?],
            )?;
            conn.execute(
                "INSERT INTO metadata (key, value) VALUES ('shadow_bytes', ?1)",
                [shadow_bytes.to_string()],
            )?;
            conn.execute_batch("COMMIT")?;
        }
        // Upgrade an existing bound store once. COUNT traverses the table's
        // B-tree; periodic status reads must instead use these fixed rows.
        conn.execute_batch("BEGIN IMMEDIATE")?;
        for name in ["objects", "prefixes"] {
            let exists: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM counters WHERE name = ?1)",
                [name],
                |row| row.get(0),
            )?;
            if !exists {
                let initialize = match name {
                    "objects" => {
                        "INSERT INTO counters(name,value) SELECT 'objects',count(*) FROM objects"
                    }
                    _ => {
                        "INSERT INTO counters(name,value) SELECT 'prefixes',count(*) FROM prefixes"
                    }
                };
                conn.execute(initialize, [])?;
            }
        }
        conn.execute_batch(
            "CREATE TRIGGER IF NOT EXISTS live_objects_insert_count
             AFTER INSERT ON objects BEGIN
                 UPDATE counters SET value = value + 1 WHERE name = 'objects';
             END;
             CREATE TRIGGER IF NOT EXISTS live_objects_delete_count
             AFTER DELETE ON objects BEGIN
                 UPDATE counters SET value = value - 1 WHERE name = 'objects';
             END;
             CREATE TRIGGER IF NOT EXISTS live_prefixes_insert_count
             AFTER INSERT ON prefixes BEGIN
                 UPDATE counters SET value = value + 1 WHERE name = 'prefixes';
             END;
             CREATE TRIGGER IF NOT EXISTS live_prefixes_delete_count
             AFTER DELETE ON prefixes BEGIN
                 UPDATE counters SET value = value - 1 WHERE name = 'prefixes';
             END;
             COMMIT;",
        )?;
        // A staged round has no effect until its overlay and cursors commit.
        conn.execute("DELETE FROM staging", [])?;
        let mut store = Self {
            conn,
            previous_shadow: Vec::new(),
        };
        store.initialize_names()?;
        store.previous_shadow = store.load_shadow(shadow_bytes)?;
        Ok(store)
    }

    fn initialize_names(&self) -> Result<()> {
        let transaction = self.conn.unchecked_transaction()?;
        transaction.execute_batch(
            "CREATE TABLE IF NOT EXISTS object_names (
                 volume INTEGER NOT NULL,
                 frn BLOB NOT NULL,
                 names TEXT NOT NULL,
                 PRIMARY KEY (volume, frn)
             ) WITHOUT ROWID;
             CREATE TRIGGER IF NOT EXISTS live_objects_invalidate_names
             AFTER UPDATE OF state ON objects BEGIN
                 DELETE FROM object_names WHERE volume=NEW.volume AND frn=NEW.frn;
             END;
             CREATE TRIGGER IF NOT EXISTS live_objects_delete_names
             AFTER DELETE ON objects BEGIN
                 DELETE FROM object_names WHERE volume=OLD.volume AND frn=OLD.frn;
             END;",
        )?;
        {
            // Older writers invalidate the derived names through the triggers.
            // Refill missing rows once at startup, keeping the source state intact.
            let mut missing = transaction.prepare(
                "SELECT o.volume,o.frn,o.state FROM objects o
                 LEFT JOIN object_names n USING(volume,frn)
                 WHERE n.frn IS NULL ORDER BY o.volume,o.frn",
            )?;
            let mut rows = missing.query([])?;
            while let Some(row) = rows.next()? {
                crate::cancel::check()?;
                let state: super::ObjectState = serde_json::from_str(row.get_ref(2)?.as_str()?)?;
                self.update_names(row.get(0)?, row.get_ref(1)?.as_blob()?, &state.paths)?;
            }
        }
        transaction.commit()?;
        Ok(())
    }

    pub fn update_names(&self, volume: u8, frn: &[u8], paths: &[Vec<u16>]) -> Result<()> {
        let mut names = String::new();
        for path in paths {
            let basename = path
                .rsplit(|unit| matches!(unit, 0x5c | 0x2f))
                .next()
                .unwrap_or(path);
            if !names.is_empty() {
                names.push('\n');
            }
            names.push_str(&String::from_utf16_lossy(basename).to_lowercase());
        }
        self.conn
            .prepare_cached(
                "INSERT INTO object_names(volume,frn,names) VALUES(?1,?2,?3)
             ON CONFLICT(volume,frn) DO UPDATE SET names=excluded.names",
            )?
            .execute(params![volume, frn, names])?;
        Ok(())
    }

    pub fn counts(&self) -> Result<(i64, i64)> {
        Ok(self.conn.query_row(
            "SELECT (SELECT value FROM counters WHERE name = 'objects'),
                    (SELECT value FROM counters WHERE name = 'prefixes')",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?)
    }

    /// A query connection never initializes schema or discards staged rounds.
    pub fn open_reader(path: &Path) -> Result<Self> {
        let conn = Connection::open_with_flags(
            path,
            rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY | rusqlite::OpenFlags::SQLITE_OPEN_NO_MUTEX,
        )?;
        conn.execute_batch(
            "PRAGMA query_only = ON;
             PRAGMA cache_size = -4096;
             PRAGMA mmap_size = 0;
             PRAGMA temp_store = FILE;",
        )?;
        Ok(Self {
            conn,
            previous_shadow: Vec::new(),
        })
    }

    pub fn begin(&mut self) -> Result<()> {
        self.conn.execute_batch("BEGIN IMMEDIATE")?;
        Ok(())
    }

    pub fn commit(&mut self, cursors: &Value, shadow: &[u8]) -> Result<()> {
        if self.conn.is_autocommit() {
            return Err(invalid("live overlay commit without active transaction").into());
        }
        if shadow.len() != self.previous_shadow.len() {
            return Err(invalid("live overlay shadow length mismatch").into());
        }
        {
            let mut save = self.conn.prepare_cached(
                "INSERT INTO shadow (page, data) VALUES (?1, ?2)
                 ON CONFLICT(page) DO UPDATE SET data = excluded.data",
            )?;
            for (page, (current, previous)) in shadow
                .chunks(SHADOW_PAGE_BYTES)
                .zip(self.previous_shadow.chunks(SHADOW_PAGE_BYTES))
                .enumerate()
            {
                if current != previous {
                    save.execute(params![i64::try_from(page)?, current])?;
                }
            }
        }
        self.conn.execute(
            "INSERT INTO metadata (key, value) VALUES ('cursors', ?1)
             ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            [serde_json::to_string(cursors)?],
        )?;
        self.conn.execute("DELETE FROM staging", [])?;
        self.conn.execute_batch("COMMIT")?;
        self.previous_shadow.copy_from_slice(shadow);
        Ok(())
    }

    pub fn rollback(&mut self) -> Result<()> {
        if !self.conn.is_autocommit() {
            self.conn.execute_batch("ROLLBACK")?;
        }
        Ok(())
    }

    pub fn cursors(&self) -> Result<Option<Value>> {
        let saved: Option<String> = self
            .conn
            .query_row(
                "SELECT value FROM metadata WHERE key = 'cursors'",
                [],
                |r| r.get(0),
            )
            .optional()?;
        saved
            .map(|value| Ok(serde_json::from_str(&value)?))
            .transpose()
    }

    pub fn load_shadow(&self, bytes: usize) -> Result<Vec<u8>> {
        let mut shadow = vec![0; bytes];
        let mut statement = self
            .conn
            .prepare("SELECT page, data FROM shadow ORDER BY page")?;
        let mut rows = statement.query([])?;
        while let Some(row) = rows.next()? {
            let page = usize::try_from(row.get::<_, i64>(0)?)?;
            let offset = page
                .checked_mul(SHADOW_PAGE_BYTES)
                .ok_or_else(|| invalid("live overlay shadow page overflow"))?;
            let data = row.get_ref(1)?.as_blob()?;
            let expected = bytes.saturating_sub(offset).min(SHADOW_PAGE_BYTES);
            if offset >= bytes || data.len() != expected {
                return Err(invalid("invalid live overlay shadow page").into());
            }
            shadow[offset..offset + expected].copy_from_slice(data);
        }
        Ok(shadow)
    }

    pub fn maintenance(&mut self) -> Result<()> {
        if !self.conn.is_autocommit() {
            return Err(invalid("live overlay maintenance during active transaction").into());
        }
        self.conn.execute_batch(
            "PRAGMA incremental_vacuum(64);
             PRAGMA wal_checkpoint(TRUNCATE);",
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct DatabasePath(std::path::PathBuf);

    impl Drop for DatabasePath {
        fn drop(&mut self) {
            for suffix in ["", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{}{suffix}", self.0.display()));
            }
        }
    }

    fn database() -> DatabasePath {
        DatabasePath(std::env::temp_dir().join(format!(
            "kite-name-cache-{}-{}.sqlite",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        )))
    }

    fn state(paths: &[&str]) -> super::super::ObjectState {
        super::super::ObjectState {
            is_dir: false,
            paths: paths
                .iter()
                .map(|path| path.encode_utf16().collect())
                .collect(),
            baseline_ordinals: vec![],
            baseline_paths: vec![],
        }
    }

    fn names(store: &Store) -> Option<String> {
        store
            .conn
            .query_row("SELECT names FROM object_names", [], |row| row.get(0))
            .optional()
            .unwrap()
    }

    #[test]
    fn names_follow_committed_changes_and_repair_older_writes() {
        let path = database();
        let binding = serde_json::json!({"test":"names"});
        let store = Store::open(&path.0, &binding, 0).unwrap();
        let original = state(&[r"D:\Project\MuMu挂机助手.exe", r"D:\Links\备用助手.exe"]);
        // An older client writes the authoritative object without a name cache.
        store
            .conn
            .execute(
                "INSERT INTO objects(volume,frn,is_dir,state) VALUES(68,x'01',0,?1)",
                [serde_json::to_string(&original).unwrap()],
            )
            .unwrap();
        assert_eq!(names(&store), None);
        drop(store);

        let mut store = Store::open(&path.0, &binding, 0).unwrap();
        assert_eq!(
            names(&store).as_deref(),
            Some("mumu挂机助手.exe\n备用助手.exe")
        );
        let renamed = state(&[r"D:\Renamed\更新助手.exe"]);
        store.begin().unwrap();
        store
            .conn
            .execute(
                "UPDATE objects SET state=?1",
                [serde_json::to_string(&renamed).unwrap()],
            )
            .unwrap();
        assert_eq!(
            names(&store),
            None,
            "updating source state invalidates cached names"
        );
        store.update_names(68, &[1], &renamed.paths).unwrap();
        assert_eq!(names(&store).as_deref(), Some("更新助手.exe"));
        store.rollback().unwrap();
        assert_eq!(
            names(&store).as_deref(),
            Some("mumu挂机助手.exe\n备用助手.exe")
        );

        store.begin().unwrap();
        store
            .conn
            .execute(
                "UPDATE objects SET state=?1",
                [serde_json::to_string(&renamed).unwrap()],
            )
            .unwrap();
        store.update_names(68, &[1], &renamed.paths).unwrap();
        store.commit(&serde_json::json!([]), &[]).unwrap();
        drop(store);
        let store = Store::open(&path.0, &binding, 0).unwrap();
        assert_eq!(names(&store).as_deref(), Some("更新助手.exe"));
        store
            .conn
            .execute(
                "UPDATE objects SET state=?1",
                [serde_json::to_string(&original).unwrap()],
            )
            .unwrap();
        assert_eq!(names(&store), None);
        drop(store);
        let store = Store::open(&path.0, &binding, 0).unwrap();
        assert_eq!(
            names(&store).as_deref(),
            Some("mumu挂机助手.exe\n备用助手.exe")
        );
        store.conn.execute("DELETE FROM objects", []).unwrap();
        assert_eq!(names(&store), None, "deletion removes derived names");
    }

    #[test]
    fn names_keep_unicode_folding_and_lossy_utf16_matching() {
        let path = database();
        let store = Store::open(&path.0, &serde_json::json!({}), 0).unwrap();
        let mut paths = state(&[r"D:\UPPER\ÄBC-Σ-MuMu.exe"]).paths;
        paths.push(vec![68, 58, 92, 0xd800, 65]);
        store.update_names(68, &[1], &paths).unwrap();
        assert_eq!(names(&store).as_deref(), Some("äbc-σ-mumu.exe\n�a"));
    }
}
