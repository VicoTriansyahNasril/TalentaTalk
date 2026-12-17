//! Cursor pagination over UUIDv7 ids (time ordered): newest first, `cursor` = last id seen.

use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use uuid::Uuid;

pub const DEFAULT_LIMIT: i64 = 20;
pub const MAX_LIMIT: i64 = 100;

#[derive(Debug, Deserialize, IntoParams, Default)]
#[into_params(parameter_in = Query)]
pub struct PageQuery {
    /// Id of the last item of the previous page.
    pub cursor: Option<Uuid>,
    /// 1–100, default 20.
    pub limit: Option<i64>,
    /// Case-insensitive search.
    pub q: Option<String>,
}

impl PageQuery {
    pub fn limit(&self) -> i64 {
        clamp_limit(self.limit)
    }

    /// `%term%` pattern with LIKE wildcards escaped, or `None` for an empty search.
    pub fn pattern(&self) -> Option<String> {
        like_pattern(self.q.as_deref())
    }
}

/// Page size within 1–100 (default 20).
pub fn clamp_limit(limit: Option<i64>) -> i64 {
    limit.unwrap_or(DEFAULT_LIMIT).clamp(1, MAX_LIMIT)
}

/// `%term%` pattern with LIKE wildcards escaped, or `None` for an empty search.
pub fn like_pattern(q: Option<&str>) -> Option<String> {
    let q = q?.trim();
    if q.is_empty() {
        return None;
    }
    let escaped = q.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_");
    Some(format!("%{escaped}%"))
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<Uuid>,
}

impl<T> Page<T> {
    /// Expects `limit + 1` rows; the extra row only signals that another page exists.
    pub fn from_rows(mut rows: Vec<T>, limit: i64, id_of: impl Fn(&T) -> Uuid) -> Self {
        let has_more = rows.len() as i64 > limit;
        rows.truncate(limit as usize);
        let next_cursor = if has_more { rows.last().map(&id_of) } else { None };
        Self {
            items: rows,
            next_cursor,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pattern_escapes_wildcards() {
        let q = PageQuery {
            q: Some(" 50%_a ".into()),
            ..Default::default()
        };
        assert_eq!(q.pattern().unwrap(), "%50\\%\\_a%");
        assert!(
            PageQuery {
                q: Some("  ".into()),
                ..Default::default()
            }
            .pattern()
            .is_none()
        );
    }

    #[test]
    fn limit_is_clamped() {
        assert_eq!(
            PageQuery {
                limit: Some(0),
                ..Default::default()
            }
            .limit(),
            1
        );
        assert_eq!(
            PageQuery {
                limit: Some(500),
                ..Default::default()
            }
            .limit(),
            100
        );
        assert_eq!(PageQuery::default().limit(), 20);
    }

    #[test]
    fn next_cursor_only_when_more_rows() {
        let ids: Vec<Uuid> = (0..3).map(|_| Uuid::now_v7()).collect();
        let page = Page::from_rows(ids.clone(), 2, |id| *id);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next_cursor, Some(ids[1]));
        let page = Page::from_rows(ids[..2].to_vec(), 2, |id| *id);
        assert!(page.next_cursor.is_none());
    }
}
