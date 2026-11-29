//! Delivery records from macOS Notification Center.
//!
//! Notification Center keeps every delivered notification in
//! `~/Library/Group Containers/group.com.apple.usernoted/db2/db`; the `record` table holds one row
//! per delivery and the payload is a binary property list. Reading it needs Full Disk Access, so
//! every failure here is reported to the frontend as a permission problem rather than a bug.

use std::{
    fs::Metadata,
    io::Cursor,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, ErrorCode, OpenFlags, OptionalExtension};

/// Seconds between the Core Data epoch (2001-01-01) and the Unix epoch.
const CORE_DATA_EPOCH: f64 = 978_307_200.0;

/// The database and its write-ahead log, relative to the user's home.
const DATABASE_DIR: &str = "Library/Group Containers/group.com.apple.usernoted/db2";
const DATABASE_FILE: &str = "db";
const WAL_FILE: &str = "db-wal";

/// The chat applications the island reports. macOS stores bundle identifiers in lower case.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Source {
    Qq,
    WeChat,
}

impl Source {
    const ALL: [Self; 2] = [Self::Qq, Self::WeChat];

    pub(super) fn identifier(self) -> &'static str {
        match self {
            Self::Qq => "com.tencent.qq",
            Self::WeChat => "com.tencent.xinwechat",
        }
    }

    /// How the app log names it.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Qq => "qq",
            Self::WeChat => "wechat",
        }
    }
}

/// One delivered notification of a chat application.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Record {
    pub(super) id: i64,
    pub(super) source: Source,
    pub(super) title: String,
    pub(super) body: String,
    pub(super) received_at: u64,
}

/// One delivered notification as the database holds it, before it is recognized.
#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub(super) id: i64,
    pub(super) identifier: String,
    pub(super) data: Option<Vec<u8>>,
    pub(super) delivered: Option<f64>,
}

/// What has to change for a notification to be worth reading again: when it was delivered and how
/// big its payload is. QQ and WeChat each keep one notification per conversation, and the next
/// message rewrites that one — whether as another row or in place — so the record id on its own
/// cannot say whether what a row holds has already been shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Fingerprint {
    delivered: Option<f64>,
    len: Option<i64>,
}

/// One notification the database still holds, as the cheap read sees it: enough to tell whether it
/// changed, without its payload.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Entry {
    pub(super) id: i64,
    pub(super) fingerprint: Fingerprint,
}

/// Every QQ and WeChat notification the database still holds, oldest first, with what each one
/// carries. Notification Center drops a record once the notification is cleared, so this stays a
/// short list, and reading it never touches a payload.
pub(super) fn current() -> Result<Vec<Entry>, Failure> {
    let connection = open()?;
    let filter = Source::ALL
        .map(|source| format!("lower(app.identifier) = '{}'", source.identifier()))
        .join(" or ");
    let query = format!(
        "select record.rec_id, record.delivered_date, length(record.data)
         from record join app on app.app_id = record.app_id
         where record.delivered_date is not null and record.delivered_date > 0
           and ({filter})
         order by record.rec_id"
    );
    let mut statement = connection.prepare(&query).map_err(Failure::read)?;
    let entries = statement
        .query_map([], |row| {
            Ok(Entry {
                id: row.get(0)?,
                fingerprint: Fingerprint { delivered: row.get(1)?, len: row.get(2)? },
            })
        })
        .map_err(Failure::read)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Failure::read)?;
    Ok(entries)
}

/// The payload of one notification, read only once its fingerprint says it changed.
pub(super) fn delivery(id: i64) -> Result<Option<Record>, Failure> {
    let connection = open()?;
    let row = connection
        .query_row(
            "select app.identifier, record.data, record.delivered_date
             from record join app on app.app_id = record.app_id
             where record.rec_id = ?1",
            [id],
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, Option<Vec<u8>>>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                ))
            },
        )
        .optional()
        .map_err(Failure::read)?;
    let Some((identifier, data, delivered)) = row else {
        // Cleared between the listing and this read: there is nothing left to show.
        return Ok(None);
    };
    let Some(source) = source_of(&identifier) else {
        return Ok(None);
    };
    let Some((title, body)) = data.as_deref().and_then(message_text) else {
        return Ok(None);
    };
    Ok((!title.is_empty() || !body.is_empty()).then(|| Record {
        id,
        source,
        title,
        body,
        received_at: received_at(delivered),
    }))
}

/// The rows any set of bundle identifiers delivered. The manual database test reads an app that is
/// certain to have delivered notifications, since QQ and WeChat may have none at hand.
#[cfg(test)]
pub(super) fn rows_after(after: i64, identifiers: &[&str]) -> Result<(Vec<Row>, i64), Failure> {
    let connection = open()?;
    let filter = vec!["lower(app.identifier) = ?"; identifiers.len()].join(" or ");
    let query = format!(
        "select record.rec_id, app.identifier, record.data, record.delivered_date
         from record join app on app.app_id = record.app_id
         where record.rec_id > ?
           and record.delivered_date is not null and record.delivered_date > 0
           and ({filter})
         order by record.rec_id"
    );
    let mut statement = connection
        .prepare(&query)
        .map_err(Failure::read)?;
    let mut parameters = vec![rusqlite::types::Value::Integer(after)];
    parameters.extend(
        identifiers
            .iter()
            .map(|identifier| rusqlite::types::Value::Text(identifier.to_lowercase())),
    );
    let rows = statement
        .query_map(rusqlite::params_from_iter(parameters), |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, Option<Vec<u8>>>(2)?,
                row.get::<_, Option<f64>>(3)?,
            ))
        })
        .map_err(Failure::read)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Failure::read)?;

    let mut collected = Vec::new();
    let mut scanned = after;
    for (id, identifier, data, delivered) in rows {
        scanned = scanned.max(id);
        collected.push(Row { id, identifier, data, delivered });
    }
    Ok((collected, scanned))
}

/// The newest delivery in the whole database. The listener adopts it at startup so a launch never
/// replays the notification history that is already on screen.
pub(super) fn latest_id() -> Result<i64, Failure> {
    let connection = open()?;
    connection
        .query_row("select coalesce(max(rec_id), 0) from record", [], |row| row.get(0))
        .map_err(Failure::read)
}

/// Why a read failed: the system refused the file (Full Disk Access is missing) or the read hit
/// something the next attempt can pass, such as a database that was mid-write.
#[derive(Debug)]
pub(super) enum Failure {
    /// macOS denied the database: Full Disk Access has not been granted to this app.
    Blocked(String),
    /// Any other failure. The read is retried immediately rather than every few seconds.
    Other(String),
}

impl Failure {
    pub(super) fn message(&self) -> (&'static str, &str) {
        match self {
            Self::Blocked(error) => (FULL_DISK_ACCESS_HINT, error),
            Self::Other(error) => ("读取系统通知失败。", error),
        }
    }

    /// Classifies what SQLite reported. Only a database that could not be opened at all is the
    /// system refusing it; a busy or locked one is Notification Center writing to it, and locking
    /// the island out for ten seconds over that is what makes a delivery look late.
    pub(super) fn read(error: rusqlite::Error) -> Self {
        if match &error {
            rusqlite::Error::SqliteFailure(inner, _) => matches!(
                inner.code,
                ErrorCode::CannotOpen | ErrorCode::PermissionDenied | ErrorCode::NotADatabase
            ),
            _ => false,
        } {
            Self::Blocked(error.to_string())
        } else {
            Self::Other(error.to_string())
        }
    }

    /// Whether macOS refused the database itself (Full Disk Access is missing).
    pub(super) fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked(_))
    }
}

/// How the database looked when it was last read. Notification Center writes a delivery into the
/// write-ahead log as it arrives, so one of these changing is the earliest sign of something new
/// to read — well before the island is willing to read the whole database again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stamp {
    database: Option<FileStamp>,
    log: Option<FileStamp>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct FileStamp {
    len: u64,
    modified: Option<SystemTime>,
}

impl FileStamp {
    fn of(path: &Path) -> Option<Self> {
        Some(Self::from(&std::fs::metadata(path).ok()?))
    }
}

impl From<&Metadata> for FileStamp {
    fn from(metadata: &Metadata) -> Self {
        Self { len: metadata.len(), modified: metadata.modified().ok() }
    }
}

/// The current stamp, or `None` while neither file can be found.
pub(super) fn stamp() -> Option<Stamp> {
    let dir = database_dir()?;
    let stamp = Stamp {
        database: FileStamp::of(&dir.join(DATABASE_FILE)),
        log: FileStamp::of(&dir.join(WAL_FILE)),
    };
    (stamp.database.is_some() || stamp.log.is_some()).then_some(stamp)
}

/// What the settings page shows while macOS refuses the notification database.
pub(super) const FULL_DISK_ACCESS_HINT: &str =
    "需要「完全磁盘访问权限」：系统设置 → 隐私与安全性 → 完全磁盘访问权限，勾选 Fly Island，然后重新启动应用。";

fn database_dir() -> Option<PathBuf> {
    std::env::var_os("HOME").map(|home| PathBuf::from(home).join(DATABASE_DIR))
}

fn open() -> Result<Connection, Failure> {
    let dir = database_dir().ok_or_else(|| Failure::Other("找不到用户主目录，无法读取系统通知。".into()))?;
    Connection::open_with_flags(dir.join(DATABASE_FILE), OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(Failure::read)
}

fn source_of(identifier: &str) -> Option<Source> {
    Source::ALL
        .into_iter()
        .find(|source| identifier.eq_ignore_ascii_case(source.identifier()))
}

/// The `req` dictionary of a delivered notification: its title and body.
pub(super) fn message_text(data: &[u8]) -> Option<(String, String)> {
    let value = plist::Value::from_reader(Cursor::new(data)).ok()?;
    let request = value
        .as_dictionary()
        .and_then(|root| root.get("req"))
        .and_then(plist::Value::as_dictionary)?;
    Some((text(request, "titl"), text(request, "body")))
}

fn text(dictionary: &plist::Dictionary, key: &str) -> String {
    dictionary
        .get(key)
        .and_then(plist::Value::as_string)
        .unwrap_or_default()
        .trim()
        .to_string()
}

/// `delivered_date` is in Core Data seconds; without one the notification could not have been seen.
pub(super) fn received_at(delivered: Option<f64>) -> u64 {
    let Some(seconds) = delivered.filter(|value| value.is_finite() && *value > 0.0) else {
        return SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as u64)
            .unwrap_or_default();
    };
    (((seconds + CORE_DATA_EPOCH) * 1000.0).round()).max(0.0) as u64
}
