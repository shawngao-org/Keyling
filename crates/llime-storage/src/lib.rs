pub mod dict_sync;

use crossbeam_channel::{bounded, Sender};
use llime_engine::{export_gboard_tsv, parse_gboard_tsv, DynamicWordStats, GboardDictEntry};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::thread::{self, JoinHandle};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum StorageError {
    #[error("sqlite error: {0}")]
    Sqlite(#[from] rusqlite::Error),
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("storage worker closed")]
    WorkerClosed,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct VocabEntry {
    pub source_word: String,
    pub target_word: String,
    pub source_lang: String,
    pub target_lang: String,
    pub ipa: String,
    pub pos: String,
    pub meaning: String,
    pub example: String,
    pub added_at_secs: u64,
    pub review_count: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ClipboardItem {
    pub id: String,
    pub content_type: String,
    pub text_content: String,
    pub image_path: String,
    pub source_app: String,
    pub pinned: bool,
    pub created_at_secs: u64,
    pub updated_at_secs: u64,
}

#[derive(Debug, Clone, Default)]
pub struct LoadedStorageState {
    pub user_words: Vec<DynamicWordStats>,
    pub learned_bigrams: Vec<(String, String, u32)>,
    pub vocab_entries: Vec<VocabEntry>,
    pub clipboard_items: Vec<ClipboardItem>,
}

enum StorageCommand {
    UpsertWord(DynamicWordStats),
    UpsertBigram {
        prev: String,
        next: String,
    },
    UpsertVocab(VocabEntry),
    DeleteVocab {
        source_word: String,
        target_lang: String,
    },
    UpsertClipboard {
        item: ClipboardItem,
        max_items: usize,
    },
    SetClipboardPinned {
        id: String,
        pinned: bool,
    },
    DeleteClipboard {
        id: String,
    },
    ClearClipboard {
        include_pinned: bool,
    },
    ListClipboard(Sender<Result<Vec<ClipboardItem>, String>>),
    ImportGboardBatch {
        entries: Vec<GboardDictEntry>,
        now_secs: u64,
    },
    LoadAll(Sender<Result<LoadedStorageState, String>>),
    ListVocab(Sender<Result<Vec<VocabEntry>, String>>),
    ExportGboard(Sender<Result<String, String>>),
    Flush(Sender<()>),
    Shutdown,
}

/// Strictly non-blocking SQLite storage facade.
/// All disk IO runs exclusively on a dedicated background thread using WAL mode,
/// guaranteeing zero disk IO on the main keystroke thread.
pub struct AsyncStorage {
    tx: Sender<StorageCommand>,
    worker: Option<JoinHandle<()>>,
    db_path: Option<PathBuf>,
}

impl AsyncStorage {
    pub fn default_db_path() -> PathBuf {
        let base = dirs::data_local_dir()
            .or_else(dirs::home_dir)
            .unwrap_or_else(|| PathBuf::from("."));
        let target = base.join("Keyling").join("keyling_user.db");
        if !target.exists() {
            let legacy = base.join("LearnLanguageIME").join("llime_user.db");
            if legacy.exists() {
                if let Some(parent) = target.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::copy(&legacy, &target);
                for suffix in ["-wal", "-shm"] {
                    let legacy_side = PathBuf::from(format!("{}{}", legacy.display(), suffix));
                    if legacy_side.exists() {
                        let target_side = PathBuf::from(format!("{}{}", target.display(), suffix));
                        let _ = std::fs::copy(&legacy_side, &target_side);
                    }
                }
            }
        }
        target
    }

    pub fn open_file(path: impl AsRef<Path>) -> Result<Self, StorageError> {
        let path = path.as_ref().to_path_buf();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path)?;
        init_schema(&conn)?;
        Ok(Self::spawn_worker(conn, Some(path)))
    }

    pub fn open_in_memory() -> Result<Self, StorageError> {
        let conn = Connection::open_in_memory()?;
        init_schema(&conn)?;
        Ok(Self::spawn_worker(conn, None))
    }

    fn spawn_worker(conn: Connection, db_path: Option<PathBuf>) -> Self {
        let (tx, rx) = bounded::<StorageCommand>(2048);
        let handle = thread::Builder::new()
            .name("llime-sqlite-worker".into())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        StorageCommand::UpsertWord(st) => {
                            let _ = conn.execute(
                                "INSERT INTO user_words (word, pinyin, count, last_used_secs, is_user_coined)
                                 VALUES (?1, ?2, ?3, ?4, ?5)
                                 ON CONFLICT(word) DO UPDATE SET
                                    pinyin = CASE WHEN excluded.pinyin != '' THEN excluded.pinyin ELSE user_words.pinyin END,
                                    count = excluded.count,
                                    last_used_secs = excluded.last_used_secs,
                                    is_user_coined = MAX(user_words.is_user_coined, excluded.is_user_coined)",
                                params![
                                    st.word,
                                    st.pinyin,
                                    st.count as i64,
                                    st.last_used_secs as i64,
                                    if st.is_user_coined { 1i64 } else { 0i64 }
                                ],
                            );
                        }
                        StorageCommand::UpsertBigram { prev, next } => {
                            let _ = conn.execute(
                                "INSERT INTO learned_bigrams (prev_word, next_word, count)
                                 VALUES (?1, ?2, 1)
                                 ON CONFLICT(prev_word, next_word) DO UPDATE SET count = count + 1",
                                params![prev, next],
                            );
                        }
                        StorageCommand::UpsertVocab(v) => {
                            let _ = conn.execute(
                                "INSERT INTO vocab_book
                                 (source_word, target_word, source_lang, target_lang, ipa, pos, meaning, example, added_at_secs, review_count)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                                 ON CONFLICT(source_word, target_lang) DO UPDATE SET
                                    target_word = excluded.target_word,
                                    ipa = excluded.ipa,
                                    pos = excluded.pos,
                                    meaning = excluded.meaning,
                                    example = excluded.example,
                                    added_at_secs = excluded.added_at_secs",
                                params![
                                    v.source_word,
                                    v.target_word,
                                    v.source_lang,
                                    v.target_lang,
                                    v.ipa,
                                    v.pos,
                                    v.meaning,
                                    v.example,
                                    v.added_at_secs as i64,
                                    v.review_count as i64
                                ],
                            );
                        }
                        StorageCommand::DeleteVocab {
                            source_word,
                            target_lang,
                        } => {
                            let _ = conn.execute(
                                "DELETE FROM vocab_book WHERE source_word = ?1 AND target_lang = ?2",
                                params![source_word, target_lang],
                            );
                        }
                        StorageCommand::UpsertClipboard { item, max_items } => {
                            let _ = conn.execute(
                                "INSERT INTO clipboard_history
                                 (id, content_type, text_content, image_path, source_app, pinned, created_at_secs, updated_at_secs)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                                 ON CONFLICT(id) DO UPDATE SET
                                    text_content = excluded.text_content,
                                    image_path = CASE WHEN excluded.image_path != '' THEN excluded.image_path ELSE clipboard_history.image_path END,
                                    source_app = CASE WHEN excluded.source_app != '' THEN excluded.source_app ELSE clipboard_history.source_app END,
                                    updated_at_secs = excluded.updated_at_secs",
                                params![
                                    item.id,
                                    item.content_type,
                                    item.text_content,
                                    item.image_path,
                                    item.source_app,
                                    if item.pinned { 1i64 } else { 0i64 },
                                    item.created_at_secs as i64,
                                    item.updated_at_secs as i64
                                ],
                            );
                            let keep = max_items.clamp(10, 500) as i64;
                            if let Ok(mut stmt) = conn.prepare(
                                "SELECT id, image_path FROM clipboard_history
                                 WHERE pinned = 0
                                 ORDER BY updated_at_secs DESC
                                 LIMIT -1 OFFSET ?1",
                            ) {
                                if let Ok(rows) = stmt.query_map(params![keep], |row| {
                                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                                }) {
                                    let stale: Vec<(String, String)> =
                                        rows.filter_map(Result::ok).collect();
                                    for (stale_id, img_path) in stale {
                                        let _ = conn.execute(
                                            "DELETE FROM clipboard_history WHERE id = ?1",
                                            params![stale_id],
                                        );
                                        if !img_path.is_empty() {
                                            let _ = std::fs::remove_file(&img_path);
                                        }
                                    }
                                }
                            }
                        }
                        StorageCommand::SetClipboardPinned { id, pinned } => {
                            let _ = conn.execute(
                                "UPDATE clipboard_history SET pinned = ?1 WHERE id = ?2",
                                params![if pinned { 1i64 } else { 0i64 }, id],
                            );
                        }
                        StorageCommand::DeleteClipboard { id } => {
                            let img_path: Option<String> = conn
                                .query_row(
                                    "SELECT image_path FROM clipboard_history WHERE id = ?1",
                                    params![&id],
                                    |row| row.get(0),
                                )
                                .ok();
                            let _ = conn.execute(
                                "DELETE FROM clipboard_history WHERE id = ?1",
                                params![id],
                            );
                            if let Some(p) = img_path {
                                if !p.is_empty() {
                                    let _ = std::fs::remove_file(p);
                                }
                            }
                        }
                        StorageCommand::ClearClipboard { include_pinned } => {
                            let query = if include_pinned {
                                "SELECT image_path FROM clipboard_history WHERE image_path != ''"
                            } else {
                                "SELECT image_path FROM clipboard_history WHERE pinned = 0 AND image_path != ''"
                            };
                            if let Ok(mut stmt) = conn.prepare(query) {
                                if let Ok(rows) = stmt.query_map([], |row| row.get::<_, String>(0)) {
                                    for p in rows.filter_map(Result::ok) {
                                        let _ = std::fs::remove_file(p);
                                    }
                                }
                            }
                            if include_pinned {
                                let _ = conn.execute("DELETE FROM clipboard_history", []);
                            } else {
                                let _ = conn.execute(
                                    "DELETE FROM clipboard_history WHERE pinned = 0",
                                    [],
                                );
                            }
                        }
                        StorageCommand::ListClipboard(reply) => {
                            let res = query_clipboard(&conn).map_err(|e| e.to_string());
                            let _ = reply.send(res);
                        }
                        StorageCommand::ImportGboardBatch { entries, now_secs } => {
                            if let Ok(tx_sql) = conn.unchecked_transaction() {
                                for e in entries {
                                    let _ = tx_sql.execute(
                                        "INSERT INTO user_words (word, pinyin, count, last_used_secs, is_user_coined)
                                         VALUES (?1, ?2, 1, ?3, 1)
                                         ON CONFLICT(word) DO UPDATE SET
                                            pinyin = excluded.pinyin,
                                            last_used_secs = excluded.last_used_secs,
                                            is_user_coined = 1",
                                        params![e.word, e.shortcut, now_secs as i64],
                                    );
                                }
                                let _ = tx_sql.commit();
                            }
                        }
                        StorageCommand::LoadAll(reply) => {
                            let res = query_all(&conn).map_err(|e| e.to_string());
                            let _ = reply.send(res);
                        }
                        StorageCommand::ListVocab(reply) => {
                            let res = query_vocab(&conn).map_err(|e| e.to_string());
                            let _ = reply.send(res);
                        }
                        StorageCommand::ExportGboard(reply) => {
                            let res = query_user_words(&conn)
                                .map(|words| {
                                    let items: Vec<GboardDictEntry> = words
                                        .into_iter()
                                        .filter(|w| !w.pinyin.is_empty())
                                        .map(|w| GboardDictEntry {
                                            shortcut: w.pinyin,
                                            word: w.word,
                                            locale: "zh-CN".to_string(),
                                        })
                                        .collect();
                                    export_gboard_tsv(&items)
                                })
                                .map_err(|e| e.to_string());
                            let _ = reply.send(res);
                        }
                        StorageCommand::Flush(reply) => {
                            let _ = reply.send(());
                        }
                        StorageCommand::Shutdown => break,
                    }
                }
            })
            .expect("failed to spawn llime sqlite worker thread");

        Self {
            tx,
            worker: Some(handle),
            db_path,
        }
    }

    pub fn db_path(&self) -> Option<&Path> {
        self.db_path.as_deref()
    }

    /// Fire-and-forget non-blocking write (never blocks the keystroke thread).
    pub fn record_word_async(&self, stats: DynamicWordStats) {
        let _ = self.tx.try_send(StorageCommand::UpsertWord(stats));
    }

    pub fn record_bigram_async(&self, prev: String, next: String) {
        let _ = self
            .tx
            .try_send(StorageCommand::UpsertBigram { prev, next });
    }

    pub fn upsert_vocab_async(&self, entry: VocabEntry) {
        let _ = self.tx.try_send(StorageCommand::UpsertVocab(entry));
    }

    pub fn delete_vocab_async(&self, source_word: String, target_lang: String) {
        let _ = self.tx.try_send(StorageCommand::DeleteVocab {
            source_word,
            target_lang,
        });
    }

    pub fn upsert_clipboard_async(&self, item: ClipboardItem, max_items: usize) {
        let _ = self
            .tx
            .try_send(StorageCommand::UpsertClipboard { item, max_items });
    }

    pub fn set_clipboard_pinned_async(&self, id: String, pinned: bool) {
        let _ = self
            .tx
            .try_send(StorageCommand::SetClipboardPinned { id, pinned });
    }

    pub fn delete_clipboard_async(&self, id: String) {
        let _ = self.tx.try_send(StorageCommand::DeleteClipboard { id });
    }

    pub fn clear_clipboard_async(&self, include_pinned: bool) {
        let _ = self
            .tx
            .try_send(StorageCommand::ClearClipboard { include_pinned });
    }

    pub fn list_clipboard(&self) -> Result<Vec<ClipboardItem>, StorageError> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(StorageCommand::ListClipboard(reply_tx))
            .map_err(|_| StorageError::WorkerClosed)?;
        reply_rx
            .recv()
            .map_err(|_| StorageError::WorkerClosed)?
            .map_err(|e| StorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, e)))
    }

    pub fn import_gboard_tsv_async(&self, content: &str, now_secs: u64) -> Vec<GboardDictEntry> {
        let parsed = parse_gboard_tsv(content);
        let _ = self.tx.try_send(StorageCommand::ImportGboardBatch {
            entries: parsed.clone(),
            now_secs,
        });
        parsed
    }

    /// Load initial persisted state (intended for startup hydration or Preferences UI).
    pub fn load_all(&self) -> Result<LoadedStorageState, StorageError> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(StorageCommand::LoadAll(reply_tx))
            .map_err(|_| StorageError::WorkerClosed)?;
        reply_rx
            .recv()
            .map_err(|_| StorageError::WorkerClosed)?
            .map_err(|e| StorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, e)))
    }

    pub fn list_vocab(&self) -> Result<Vec<VocabEntry>, StorageError> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(StorageCommand::ListVocab(reply_tx))
            .map_err(|_| StorageError::WorkerClosed)?;
        reply_rx
            .recv()
            .map_err(|_| StorageError::WorkerClosed)?
            .map_err(|e| StorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, e)))
    }

    pub fn export_gboard_tsv(&self) -> Result<String, StorageError> {
        let (reply_tx, reply_rx) = bounded(1);
        self.tx
            .send(StorageCommand::ExportGboard(reply_tx))
            .map_err(|_| StorageError::WorkerClosed)?;
        reply_rx
            .recv()
            .map_err(|_| StorageError::WorkerClosed)?
            .map_err(|e| StorageError::Io(std::io::Error::new(std::io::ErrorKind::Other, e)))
    }

    /// Wait for all queued background writes to commit (useful in tests & clean shutdown).
    pub fn flush(&self) {
        let (reply_tx, reply_rx) = bounded(1);
        if self.tx.send(StorageCommand::Flush(reply_tx)).is_ok() {
            let _ = reply_rx.recv();
        }
    }
}

impl Drop for AsyncStorage {
    fn drop(&mut self) {
        let _ = self.tx.send(StorageCommand::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         CREATE TABLE IF NOT EXISTS user_words (
             word TEXT PRIMARY KEY,
             pinyin TEXT NOT NULL,
             count INTEGER NOT NULL DEFAULT 1,
             last_used_secs INTEGER NOT NULL DEFAULT 0,
             is_user_coined INTEGER NOT NULL DEFAULT 0
         );
         CREATE TABLE IF NOT EXISTS learned_bigrams (
             prev_word TEXT NOT NULL,
             next_word TEXT NOT NULL,
             count INTEGER NOT NULL DEFAULT 1,
             PRIMARY KEY (prev_word, next_word)
         );
         CREATE TABLE IF NOT EXISTS vocab_book (
             source_word TEXT NOT NULL,
             target_word TEXT NOT NULL,
             source_lang TEXT NOT NULL,
             target_lang TEXT NOT NULL,
             ipa TEXT NOT NULL DEFAULT '',
             pos TEXT NOT NULL DEFAULT '',
             meaning TEXT NOT NULL DEFAULT '',
             example TEXT NOT NULL DEFAULT '',
             added_at_secs INTEGER NOT NULL DEFAULT 0,
             review_count INTEGER NOT NULL DEFAULT 0,
             PRIMARY KEY (source_word, target_lang)
         );
         CREATE TABLE IF NOT EXISTS clipboard_history (
             id TEXT PRIMARY KEY,
             content_type TEXT NOT NULL DEFAULT 'text',
             text_content TEXT NOT NULL DEFAULT '',
             image_path TEXT NOT NULL DEFAULT '',
             source_app TEXT NOT NULL DEFAULT '',
             pinned INTEGER NOT NULL DEFAULT 0,
             created_at_secs INTEGER NOT NULL DEFAULT 0,
             updated_at_secs INTEGER NOT NULL DEFAULT 0
         );",
    )
}

fn query_user_words(conn: &Connection) -> rusqlite::Result<Vec<DynamicWordStats>> {
    let mut stmt = conn.prepare(
        "SELECT word, pinyin, count, last_used_secs, is_user_coined FROM user_words",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(DynamicWordStats {
            word: row.get(0)?,
            pinyin: row.get(1)?,
            count: row.get::<_, i64>(2)?.max(0) as u32,
            last_used_secs: row.get::<_, i64>(3)?.max(0) as u64,
            is_user_coined: row.get::<_, i64>(4)? != 0,
        })
    })?;
    rows.collect()
}

fn query_vocab(conn: &Connection) -> rusqlite::Result<Vec<VocabEntry>> {
    let mut stmt = conn.prepare(
        "SELECT source_word, target_word, source_lang, target_lang, ipa, pos, meaning, example, added_at_secs, review_count
         FROM vocab_book ORDER BY added_at_secs DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(VocabEntry {
            source_word: row.get(0)?,
            target_word: row.get(1)?,
            source_lang: row.get(2)?,
            target_lang: row.get(3)?,
            ipa: row.get(4)?,
            pos: row.get(5)?,
            meaning: row.get(6)?,
            example: row.get(7)?,
            added_at_secs: row.get::<_, i64>(8)?.max(0) as u64,
            review_count: row.get::<_, i64>(9)?.max(0) as u32,
        })
    })?;
    rows.collect()
}

fn query_clipboard(conn: &Connection) -> rusqlite::Result<Vec<ClipboardItem>> {
    let mut stmt = conn.prepare(
        "SELECT id, content_type, text_content, image_path, source_app, pinned, created_at_secs, updated_at_secs
         FROM clipboard_history
         ORDER BY pinned DESC, updated_at_secs DESC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(ClipboardItem {
            id: row.get(0)?,
            content_type: row.get(1)?,
            text_content: row.get(2)?,
            image_path: row.get(3)?,
            source_app: row.get(4)?,
            pinned: row.get::<_, i64>(5)? != 0,
            created_at_secs: row.get::<_, i64>(6)?.max(0) as u64,
            updated_at_secs: row.get::<_, i64>(7)?.max(0) as u64,
        })
    })?;
    rows.collect()
}

fn query_all(conn: &Connection) -> rusqlite::Result<LoadedStorageState> {
    let user_words = query_user_words(conn)?;
    let vocab_entries = query_vocab(conn)?;
    let clipboard_items = query_clipboard(conn)?;
    let mut stmt = conn.prepare("SELECT prev_word, next_word, count FROM learned_bigrams")?;
    let learned_bigrams = stmt
        .query_map([], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, i64>(2)?.max(0) as u32,
            ))
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(LoadedStorageState {
        user_words,
        learned_bigrams,
        vocab_entries,
        clipboard_items,
    })
}

/// Export Vocabulary Book to Anki-compatible TSV (`Front\tBack\tTags`).
pub fn export_vocab_anki_tsv(entries: &[VocabEntry]) -> String {
    let mut out = String::from("#separator:tab\n#html:false\n");
    for e in entries {
        let back = format!(
            "{} {} {} | {} {}",
            e.target_word, e.ipa, e.pos, e.meaning, e.example
        )
        .trim()
        .to_string();
        out.push_str(&format!(
            "{}\t{}\tllime::{}-{}\n",
            sanitize_tab(&e.source_word),
            sanitize_tab(&back),
            e.source_lang,
            e.target_lang
        ));
    }
    out
}

/// Export Vocabulary Book to standard RFC-4180 CSV.
pub fn export_vocab_csv(entries: &[VocabEntry]) -> String {
    let mut out = String::from("source_word,target_word,ipa,pos,meaning,example,added_at_secs\n");
    for e in entries {
        out.push_str(&format!(
            "{},{},{},{},{},{},{}\n",
            csv_escape(&e.source_word),
            csv_escape(&e.target_word),
            csv_escape(&e.ipa),
            csv_escape(&e.pos),
            csv_escape(&e.meaning),
            csv_escape(&e.example),
            e.added_at_secs
        ));
    }
    out
}

fn sanitize_tab(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn csv_escape(s: &str) -> String {
    if s.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_storage_persists_words_vocab_and_exports() {
        let storage = AsyncStorage::open_in_memory().unwrap();
        storage.record_word_async(DynamicWordStats {
            word: "自造词测试".into(),
            pinyin: "zizaociceshi".into(),
            count: 3,
            last_used_secs: 1000,
            is_user_coined: true,
        });
        storage.record_bigram_async("学习".into(), "英语".into());
        storage.upsert_vocab_async(VocabEntry {
            source_word: "学习".into(),
            target_word: "study".into(),
            source_lang: "zh-CN".into(),
            target_lang: "en".into(),
            ipa: "/ˈstʌdi/".into(),
            pos: "v./n.".into(),
            meaning: "获取知识或技能".into(),
            example: "I study English every day.".into(),
            added_at_secs: 2000,
            review_count: 0,
        });
        storage.flush();

        let state = storage.load_all().unwrap();
        assert_eq!(state.user_words.len(), 1);
        assert_eq!(state.user_words[0].word, "自造词测试");
        assert_eq!(state.learned_bigrams.len(), 1);
        assert_eq!(state.vocab_entries.len(), 1);
        assert_eq!(state.vocab_entries[0].target_word, "study");

        let anki = export_vocab_anki_tsv(&state.vocab_entries);
        assert!(anki.contains("学习\tstudy /ˈstʌdi/"));
        let csv = export_vocab_csv(&state.vocab_entries);
        assert!(csv.contains("学习,study,/ˈstʌdi/"));
        let gboard = storage.export_gboard_tsv().unwrap();
        assert!(gboard.contains("zizaociceshi\t自造词测试\tzh-CN"));

        // Toggle removal
        storage.delete_vocab_async("学习".into(), "en".into());
        storage.flush();
        assert!(storage.list_vocab().unwrap().is_empty());

        // Clipboard persistence, pinning & clear-unpinned
        storage.upsert_clipboard_async(
            ClipboardItem {
                id: "c1".into(),
                content_type: "text".into(),
                text_content: "first clip".into(),
                image_path: String::new(),
                source_app: "Notes".into(),
                pinned: false,
                created_at_secs: 100,
                updated_at_secs: 100,
            },
            50,
        );
        storage.upsert_clipboard_async(
            ClipboardItem {
                id: "c2".into(),
                content_type: "text".into(),
                text_content: "second clip".into(),
                image_path: String::new(),
                source_app: "Safari".into(),
                pinned: false,
                created_at_secs: 200,
                updated_at_secs: 200,
            },
            50,
        );
        storage.set_clipboard_pinned_async("c1".into(), true);
        storage.flush();
        let clips = storage.list_clipboard().unwrap();
        assert_eq!(clips.len(), 2);
        assert_eq!(clips[0].id, "c1"); // pinned floats first
        assert!(clips[0].pinned);

        storage.clear_clipboard_async(false);
        storage.flush();
        let after_clear = storage.list_clipboard().unwrap();
        assert_eq!(after_clear.len(), 1);
        assert_eq!(after_clear[0].id, "c1");
    }
}
