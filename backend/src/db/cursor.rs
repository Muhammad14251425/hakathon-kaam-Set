//! Opaque keyset cursors: base64url(`{created_at}|{id}`), ordered by `(created_at, id) desc`.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use chrono::{DateTime, Utc};
use serde::Deserialize;
use utoipa::IntoParams;
use uuid::Uuid;

use crate::error::AppError;

pub const DEFAULT_LIMIT: i64 = 20;
pub const MAX_LIMIT: i64 = 50;

#[derive(Debug, Default, Deserialize, IntoParams)]
pub struct PageQuery {
    /// Opaque cursor from the previous page's `next_cursor`.
    pub cursor: Option<String>,
    /// 1..50, default 20
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Copy)]
pub struct Cursor {
    pub created_at: DateTime<Utc>,
    pub id: Uuid,
}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        self.limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
    }

    pub fn cursor(&self) -> Result<Option<Cursor>, AppError> {
        match self.cursor.as_deref().filter(|c| !c.is_empty()) {
            None => Ok(None),
            Some(c) => decode(c).map(Some),
        }
    }

    /// `(created_at, id)` bounds for the SQL `($1::timestamptz is null or (a, b) < ($1, $2))`.
    pub fn bounds(&self) -> Result<(Option<DateTime<Utc>>, Option<Uuid>), AppError> {
        Ok(match self.cursor()? {
            Some(c) => (Some(c.created_at), Some(c.id)),
            None => (None, None),
        })
    }
}

pub fn encode(created_at: DateTime<Utc>, id: Uuid) -> String {
    URL_SAFE_NO_PAD.encode(format!("{}|{}", created_at.to_rfc3339(), id))
}

pub fn decode(s: &str) -> Result<Cursor, AppError> {
    let bad = || AppError::validation("invalid cursor");
    let raw = URL_SAFE_NO_PAD.decode(s).map_err(|_| bad())?;
    let text = String::from_utf8(raw).map_err(|_| bad())?;
    let (ts, id) = text.split_once('|').ok_or_else(bad)?;
    Ok(Cursor {
        created_at: DateTime::parse_from_rfc3339(ts)
            .map_err(|_| bad())?
            .with_timezone(&Utc),
        id: Uuid::parse_str(id).map_err(|_| bad())?,
    })
}

/// Trim a `limit + 1` result to `limit` and compute the next cursor.
pub fn paginate<T>(
    mut rows: Vec<T>,
    limit: i64,
    key: impl Fn(&T) -> (DateTime<Utc>, Uuid),
) -> (Vec<T>, Option<String>) {
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    if rows.len() > limit {
        rows.truncate(limit);
        let next = rows.last().map(|r| {
            let (ts, id) = key(r);
            encode(ts, id)
        });
        (rows, next)
    } else {
        (rows, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        let now = Utc::now();
        let id = Uuid::now_v7();
        let c = decode(&encode(now, id)).expect("decode");
        assert_eq!(c.id, id);
        assert_eq!(c.created_at, now);
        assert!(decode("not-a-cursor").is_err());
    }

    #[test]
    fn limits() {
        assert_eq!(PageQuery::default().limit(), 20);
        let q = PageQuery {
            cursor: None,
            limit: Some(500),
        };
        assert_eq!(q.limit(), 50);
    }

    #[test]
    fn paginate_sets_cursor_only_when_more() {
        let now = Utc::now();
        let rows: Vec<(DateTime<Utc>, Uuid)> = (0..3).map(|_| (now, Uuid::now_v7())).collect();
        let (items, next) = paginate(rows.clone(), 2, |r| *r);
        assert_eq!(items.len(), 2);
        assert!(next.is_some());
        let (items, next) = paginate(rows, 3, |r| *r);
        assert_eq!(items.len(), 3);
        assert!(next.is_none());
    }
}
