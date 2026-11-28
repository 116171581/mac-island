//! Delivery records from macOS Notification Center.
//!
//! Notification Center keeps every delivered notification in
//! `~/Library/Group Containers/group.com.apple.usernoted/db2/db`; the `record` table holds one row
//! per delivery and the payload is a binary property list. Reading it needs Full Disk Access, so
//! every failure here is reported to the frontend as a permission problem rather than a bug.

use std::{
    io::Cursor,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use rusqlite::{Connection, OpenFlags};

/// Seconds between the Core Data epoch (2001-01-01) and the Unix epoch.
const CORE_DATA_EPOCH: f64 = 978_307_200.0;

/// The database, relative to the user's home.
const DATABASE_PATH: &str = "Library/Group Containers/group.com.apple.usernoted/db2/db";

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
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Row {
    pub(super) id: i64,
    pub(super) identifier: String,
    pub(super) data: Option<Vec<u8>>,
    pub(super) delivered: Option<f64>,
}

/// Everything the chat applications delivered after `after`, oldest first, plus the highest record
/// id that was looked at: the caller advances its cursor even past records it does not recognize,
/// so a payload it cannot read is never re-read every second.
pub(super) fn after(after: i64) -> Result<(Vec<Record>, i64), Failure> {
    let (rows, scanned) = rows_after(after, &[Source::Qq.identifier(), Source::WeChat.identifier()])?;
    let records = rows
        .into_iter()
        .filter_map(|row| {
            let source = source_of(&row.identifier)?;
            let data = row.data?;
            let (title, body) = message_text(&data)?;
            (!title.is_empty() || !body.is_empty()).then(|| Record {
                id: row.id,
                source,
                title,
                body,
                received_at: received_at(row.delivered),
            })
        })
        .collect();
    Ok((records, scanned))
}

/// The rows any set of bundle identifiers delivered. The manual database test reads an app that is
/// certain to have delivered notifications, since QQ and WeChat may have none at hand.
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
        .map_err(Failure::blocked)?;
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
        .map_err(Failure::blocked)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(Failure::blocked)?;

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
        .map_err(Failure::blocked)
}

/// Why a read failed: the system refused the file (Full Disk Access is missing) or something else.
#[derive(Debug)]
pub(super) enum Failure {
    /// macOS denied the database: Full Disk Access has not been granted to this app.
    Blocked(String),
    Other(String),
}

impl Failure {
    pub(super) fn message(&self) -> (&'static str, &str) {
        match self {
            Self::Blocked(error) => (FULL_DISK_ACCESS_HINT, error),
            Self::Other(error) => ("读取系统通知失败。", error),
        }
    }

    fn blocked(error: impl std::fmt::Display) -> Self {
        Self::Blocked(error.to_string())
    }

    /// Whether macOS refused the database itself (Full Disk Access is missing).
    pub(super) fn is_blocked(&self) -> bool {
        matches!(self, Self::Blocked(_))
    }
}

/// What the settings page shows while macOS refuses the notification database.
pub(super) const FULL_DISK_ACCESS_HINT: &str =
    "需要「完全磁盘访问权限」：系统设置 → 隐私与安全性 → 完全磁盘访问权限，勾选 Fly Island，然后重新启动应用。";

fn open() -> Result<Connection, Failure> {
    let Some(home) = std::env::var_os("HOME") else {
        return Err(Failure::Other("找不到用户主目录，无法读取系统通知。".into()));
    };
    let path = PathBuf::from(home).join(DATABASE_PATH);
    Connection::open_with_flags(&path, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(Failure::blocked)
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
