//! Small persistent values: session state, presets, provider switches.

use super::database::Database;
use crate::error::{Error, Result};
use crate::model::now_ms;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use std::collections::HashMap;

pub fn get<T: DeserializeOwned>(db: &Database, key: &str) -> Option<T> {
    let text: Option<String> = db
        .read(|c| {
            Ok(c.query_row("SELECT value FROM app_state WHERE key = ?", [key], |r| r.get(0)).optional()?)
        })
        .ok()?;
    serde_json::from_str(&text?).ok()
}

pub fn set<T: Serialize>(db: &Database, key: &str, value: &T) -> Result<()> {
    let text = serde_json::to_string(value)?;
    db.write(|tx| {
        tx.execute(
            "INSERT INTO app_state VALUES (?, ?) ON CONFLICT (key) DO UPDATE SET value = excluded.value",
            params![key, text],
        )?;
        Ok(())
    })
}

/// Forgets every value whose key starts with `prefix`.
pub fn remove_all(db: &Database, prefix: &str) -> Result<()> {
    db.write(|tx| Ok(tx.execute("DELETE FROM app_state WHERE substr(key, 1, length(?1)) = ?1", [prefix]).map(drop)?))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresetKind {
    /// How the app looks.
    Look,
    Equalizer,
}

impl PresetKind {
    fn as_str(self) -> &'static str {
        match self {
            PresetKind::Look => "look",
            PresetKind::Equalizer => "equalizer",
        }
    }
}

#[derive(Debug, Serialize)]
pub struct Preset {
    pub id: i64,
    pub kind: PresetKind,
    pub name: String,
    pub data: Value,
}

pub fn presets(db: &Database) -> Result<Vec<Preset>> {
    db.read(|c| {
        c.prepare("SELECT id, kind, name, data FROM presets ORDER BY name COLLATE NOCASE")?
            .query_map([], |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?, r.get::<_, String>(3)?)))?
            .map(|row| {
                let (id, kind, name, data) = row?;
                let kind = if kind == "equalizer" { PresetKind::Equalizer } else { PresetKind::Look };
                Ok(Preset { id, kind, name, data: serde_json::from_str(&data)? })
            })
            .collect()
    })
}

/// Saving under an existing name replaces that preset.
pub fn save_preset(db: &Database, kind: PresetKind, name: &str, data: &Value) -> Result<()> {
    let name = name.trim();
    if name.is_empty() {
        return Err(Error::Invalid("Give the preset a name.".into()));
    }
    let text = data.to_string();
    db.write(|tx| {
        tx.execute(
            "INSERT INTO presets (kind, name, data, created_at) VALUES (?, ?, ?, ?)
             ON CONFLICT (kind, name) DO UPDATE SET data = excluded.data",
            params![kind.as_str(), name, text, now_ms()],
        )?;
        Ok(())
    })
}

pub fn delete_preset(db: &Database, id: i64) -> Result<()> {
    db.write(|tx| Ok(tx.execute("DELETE FROM presets WHERE id = ?", [id]).map(drop)?))
}

/// Providers the user switched on or off; anything absent uses its default.
pub fn provider_switches(db: &Database) -> Result<HashMap<String, bool>> {
    db.read(|c| {
        Ok(c.prepare("SELECT id, enabled FROM provider_configs")?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<rusqlite::Result<_>>()?)
    })
}

pub fn set_provider_enabled(db: &Database, id: &str, enabled: bool) -> Result<()> {
    db.write(|tx| {
        tx.execute(
            "INSERT INTO provider_configs VALUES (?, ?) ON CONFLICT (id) DO UPDATE SET enabled = excluded.enabled",
            params![id, enabled],
        )?;
        Ok(())
    })
}
