//! Smart playlist rules, compiled to parameterised SQL.

use super::tracks::{Filter, Sort};
use crate::error::{Error, Result};
use crate::model::now_ms;
use rusqlite::types::Value;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SmartRules {
    /// True: every rule must match. False: any one is enough.
    pub match_all: bool,
    pub rules: Vec<Rule>,
    #[serde(default)]
    pub sort: SmartSort,
    #[serde(default)]
    pub descending: bool,
    /// Zero means no limit.
    #[serde(default)]
    pub limit: u32,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub enum SmartSort {
    #[default]
    Artist,
    Title,
    Album,
    Year,
    Duration,
    Added,
    Plays,
    LastPlayed,
    Random,
}

impl From<SmartSort> for Sort {
    fn from(s: SmartSort) -> Sort {
        match s {
            SmartSort::Artist => Sort::Artist,
            SmartSort::Title => Sort::Title,
            SmartSort::Album => Sort::Album,
            SmartSort::Year => Sort::Year,
            SmartSort::Duration => Sort::Duration,
            SmartSort::Added => Sort::Added,
            SmartSort::Plays => Sort::Plays,
            SmartSort::LastPlayed => Sort::LastPlayed,
            SmartSort::Random => Sort::Random,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Rule {
    pub field: Field,
    pub op: Op,
    #[serde(default)]
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Field {
    Title,
    Artist,
    Album,
    Genre,
    /// Codec name, e.g. FLAC.
    Format,
    Year,
    /// Minutes.
    Duration,
    PlayCount,
    /// Days since the track was added.
    Added,
    /// Days since it was last played.
    LastPlayed,
    Favorite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Op {
    Is,
    IsNot,
    Contains,
    NotContains,
    AtLeast,
    AtMost,
    /// Within the last N days.
    InLast,
    NotInLast,
}

impl Rule {
    fn compile(&self) -> Result<(String, Vec<Value>)> {
        let unsupported = || {
            Error::Invalid(format!("\"{:?}\" cannot be combined with \"{:?}\" in a rule.", self.field, self.op))
        };
        let number = || {
            self.value
                .trim()
                .replace(',', ".")
                .parse::<f64>()
                .ok()
                .filter(|n| n.is_finite())
                .ok_or_else(|| Error::Invalid(format!("\"{}\" is not a number.", self.value)))
        };

        match self.field {
            Field::Title | Field::Artist | Field::Album | Field::Genre | Field::Format => {
                let column = match self.field {
                    Field::Title => "t.title",
                    Field::Artist => "t.artist",
                    Field::Album => "t.album",
                    Field::Genre => "t.genre",
                    _ => "t.codec",
                };
                let value = self.value.trim().to_owned();
                let like = format!(
                    "%{}%",
                    value.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_")
                );
                Ok(match self.op {
                    Op::Is => (format!("{column} = ? COLLATE NOCASE"), vec![value.into()]),
                    Op::IsNot => (format!("{column} <> ? COLLATE NOCASE"), vec![value.into()]),
                    Op::Contains => (format!("{column} LIKE ? ESCAPE '\\'"), vec![like.into()]),
                    Op::NotContains => (format!("{column} NOT LIKE ? ESCAPE '\\'"), vec![like.into()]),
                    _ => return Err(unsupported()),
                })
            }
            Field::Year | Field::PlayCount | Field::Duration => {
                let (column, scale) = match self.field {
                    Field::Year => ("t.year", 1.0),
                    Field::PlayCount => ("t.play_count", 1.0),
                    _ => ("t.duration_ms", 60_000.0),
                };
                let sign = match self.op {
                    Op::Is => "=",
                    Op::IsNot => "<>",
                    Op::AtLeast => ">=",
                    Op::AtMost => "<=",
                    _ => return Err(unsupported()),
                };
                Ok((format!("{column} {sign} ?"), vec![((number()? * scale) as i64).into()]))
            }
            Field::Added | Field::LastPlayed => {
                let column = if self.field == Field::Added { "t.added_at" } else { "t.last_played_at" };
                let since = now_ms() - (number()?.max(0.0) * 86_400_000.0) as i64;
                Ok(match self.op {
                    Op::InLast => (format!("{column} >= ?"), vec![since.into()]),
                    // Never played counts as "not in the last N days".
                    Op::NotInLast => {
                        (format!("({column} IS NULL OR {column} < ?)"), vec![since.into()])
                    }
                    _ => return Err(unsupported()),
                })
            }
            Field::Favorite => {
                let test = "EXISTS (SELECT 1 FROM favorites f WHERE f.kind = 'track' AND f.item_key = CAST(t.id AS TEXT))";
                match self.op {
                    Op::Is => Ok((test.into(), vec![])),
                    Op::IsNot => Ok((format!("NOT {test}"), vec![])),
                    _ => Err(unsupported()),
                }
            }
        }
    }
}

impl SmartRules {
    /// Returns the filter and the ORDER BY … LIMIT tail.
    pub fn compile(&self) -> Result<(Filter, String)> {
        let mut filter = Filter::default();
        filter.push("t.in_library = 1", []);
        if !self.rules.is_empty() {
            let mut parts = Vec::new();
            let mut values = Vec::new();
            for rule in &self.rules {
                let (sql, bound) = rule.compile()?;
                parts.push(sql);
                values.extend(bound);
            }
            let glue = if self.match_all { " AND " } else { " OR " };
            filter.push(format!("({})", parts.join(glue)), values);
        }
        let mut tail = format!("ORDER BY {}", Sort::from(self.sort).order_by(self.descending));
        if self.limit > 0 {
            tail.push_str(&format!(" LIMIT {}", self.limit));
        }
        Ok((filter, tail))
    }
}
