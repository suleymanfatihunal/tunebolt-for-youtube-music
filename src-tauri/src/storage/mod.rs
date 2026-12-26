//! Yerel SQLite deposu: ayarlar, arama geçmişi ve süreli içerik önbelleği.
//! Çerez, jeton veya hesap bilgisi burada saklanmaz.

use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Serialize, de::DeserializeOwned};

use crate::error::Result;

const SEARCH_HISTORY_LIMIT: u32 = 50;
const CACHE_LIMIT: u32 = 300;

/// Her adım bir kez uygulanır; yeni sürümler sona eklenir, eskiler değiştirilmez.
const MIGRATIONS: &[&str] = &["
    CREATE TABLE settings (key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
    CREATE TABLE search_history (query TEXT PRIMARY KEY, used_at INTEGER NOT NULL) STRICT;
    CREATE INDEX search_history_used_at ON search_history (used_at DESC);
    CREATE TABLE content_cache (key TEXT PRIMARY KEY, body TEXT NOT NULL, expires_at INTEGER NOT NULL) STRICT;
    CREATE INDEX content_cache_expires_at ON content_cache (expires_at);
"];

pub struct Storage {
    connection: Mutex<Connection>,
}

impl Storage {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(directory) = path.parent() {
            std::fs::create_dir_all(directory)?;
        }
        let connection = Connection::open(path)?;
        connection.pragma_update(None, "journal_mode", "WAL")?;
        connection.pragma_update(None, "synchronous", "NORMAL")?;
        Self::prepare(connection)
    }

    #[cfg(test)]
    fn in_memory() -> Result<Self> {
        Self::prepare(Connection::open_in_memory()?)
    }

    fn prepare(mut connection: Connection) -> Result<Self> {
        let version: u32 = connection.pragma_query_value(None, "user_version", |row| row.get(0))?;
        for (next_version, migration) in (1u32..).zip(MIGRATIONS).skip(version as usize) {
            let transaction = connection.transaction()?;
            transaction.execute_batch(migration)?;
            transaction.pragma_update(None, "user_version", next_version)?;
            transaction.commit()?;
        }
        let storage = Self { connection: Mutex::new(connection) };
        storage.remove_expired(now())?;
        Ok(storage)
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.connection.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Kayıtlı değer okunamazsa (eski biçim) yokmuş gibi davranır.
    pub fn setting<T: DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        let json: Option<String> =
            self.lock().query_row("SELECT value FROM settings WHERE key = ?1", [key], |row| row.get(0)).optional()?;
        Ok(json.and_then(|json| {
            serde_json::from_str(&json)
                .inspect_err(|error| tracing::warn!(key, %error, "ayar okunamadı, varsayılan kullanılacak"))
                .ok()
        }))
    }

    pub fn set_setting<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let json = serde_json::to_string(value)?;
        self.lock().execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, json],
        )?;
        Ok(())
    }

    pub fn add_search(&self, query: &str) -> Result<()> {
        self.add_search_at(query, now())
    }

    fn add_search_at(&self, query: &str, at: i64) -> Result<()> {
        let query = query.trim();
        if query.is_empty() {
            return Ok(());
        }
        let connection = self.lock();
        connection.execute(
            "INSERT INTO search_history (query, used_at) VALUES (?1, ?2)
             ON CONFLICT (query) DO UPDATE SET used_at = excluded.used_at",
            params![query, at],
        )?;
        connection.execute(
            "DELETE FROM search_history WHERE query NOT IN
             (SELECT query FROM search_history ORDER BY used_at DESC LIMIT ?1)",
            [SEARCH_HISTORY_LIMIT],
        )?;
        Ok(())
    }

    pub fn searches(&self) -> Result<Vec<String>> {
        let connection = self.lock();
        let mut statement = connection.prepare_cached("SELECT query FROM search_history ORDER BY used_at DESC")?;
        let rows = statement.query_map([], |row| row.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn remove_search(&self, query: &str) -> Result<()> {
        self.lock().execute("DELETE FROM search_history WHERE query = ?1", [query])?;
        Ok(())
    }

    pub fn clear_searches(&self) -> Result<()> {
        self.lock().execute("DELETE FROM search_history", [])?;
        Ok(())
    }

    pub fn cached(&self, key: &str) -> Result<Option<String>> {
        self.cached_at(key, now())
    }

    fn cached_at(&self, key: &str, at: i64) -> Result<Option<String>> {
        Ok(self
            .lock()
            .query_row("SELECT body FROM content_cache WHERE key = ?1 AND expires_at > ?2", params![key, at], |row| {
                row.get(0)
            })
            .optional()?)
    }

    pub fn cache(&self, key: &str, body: &str, lifetime: Duration) -> Result<()> {
        let expires_at = now().saturating_add_unsigned(lifetime.as_secs());
        let connection = self.lock();
        connection.execute(
            "INSERT INTO content_cache (key, body, expires_at) VALUES (?1, ?2, ?3)
             ON CONFLICT (key) DO UPDATE SET body = excluded.body, expires_at = excluded.expires_at",
            params![key, body, expires_at],
        )?;
        connection.execute(
            "DELETE FROM content_cache WHERE key NOT IN
             (SELECT key FROM content_cache ORDER BY expires_at DESC LIMIT ?1)",
            [CACHE_LIMIT],
        )?;
        Ok(())
    }

    /// Verilen önekle başlayan kayıtları siler.
    pub fn forget(&self, prefix: &str) -> Result<()> {
        self.lock().execute("DELETE FROM content_cache WHERE substr(key, 1, length(?1)) = ?1", [prefix])?;
        Ok(())
    }

    /// Hesap değişince çağrılır: başka hesabın içeriği gösterilmemeli.
    pub fn clear_cache(&self) -> Result<()> {
        self.lock().execute("DELETE FROM content_cache", [])?;
        Ok(())
    }

    fn remove_expired(&self, at: i64) -> Result<()> {
        self.lock().execute("DELETE FROM content_cache WHERE expires_at <= ?1", [at])?;
        Ok(())
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |elapsed| elapsed.as_secs().cast_signed())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_round_trip_and_ignore_unreadable_values() -> Result<()> {
        let storage = Storage::in_memory()?;
        assert_eq!(storage.setting::<bool>("tray")?, None);
        storage.set_setting("tray", &true)?;
        storage.set_setting("tray", &false)?;
        assert_eq!(storage.setting::<bool>("tray")?, Some(false));
        assert_eq!(storage.setting::<Vec<String>>("tray")?, None);
        Ok(())
    }

    #[test]
    fn search_history_is_recent_first_unique_and_bounded() -> Result<()> {
        let storage = Storage::in_memory()?;
        for i in 0..60 {
            storage.add_search_at(&format!("q{i}"), i)?;
        }
        storage.add_search_at(" q20 ", 100)?;
        storage.add_search_at("   ", 101)?;
        let searches = storage.searches()?;
        assert_eq!(searches.len(), 50);
        assert_eq!(&searches[..2], ["q20", "q59"]);
        storage.remove_search("q20")?;
        assert_eq!(storage.searches()?.first().map(String::as_str), Some("q59"));
        storage.clear_searches()?;
        assert!(storage.searches()?.is_empty());
        Ok(())
    }

    #[test]
    fn cache_expires_and_clears() -> Result<()> {
        let storage = Storage::in_memory()?;
        storage.cache("home", "{}", Duration::from_secs(60))?;
        assert_eq!(storage.cached("home")?.as_deref(), Some("{}"));
        assert_eq!(storage.cached_at("home", now() + 61)?, None);
        storage.clear_cache()?;
        assert_eq!(storage.cached("home")?, None);
        Ok(())
    }

    #[test]
    fn reopening_keeps_data() -> Result<()> {
        let directory = std::env::temp_dir().join(format!("ytm-storage-{}", std::process::id()));
        let path = directory.join("test.db");
        Storage::open(&path)?.set_setting("theme", &"dark")?;
        let theme = Storage::open(&path)?.setting::<String>("theme")?;
        std::fs::remove_dir_all(&directory)?;
        assert_eq!(theme.as_deref(), Some("dark"));
        Ok(())
    }

    #[test]
    fn forgets_only_the_given_prefix() -> Result<()> {
        let storage = Storage::in_memory()?;
        storage.cache("page:a", "1", Duration::from_secs(60))?;
        storage.cache("saved:a", "2", Duration::from_secs(60))?;
        storage.forget("page:")?;
        assert_eq!((storage.cached("page:a")?, storage.cached("saved:a")?), (None, Some("2".into())));
        Ok(())
    }
}
