//! Plugins on a clip: which ones, in order, with their settings. The
//! plugins themselves (and what their settings mean) live in qassa-plugins.
use serde::{Deserialize, Serialize};

/// Most plugins one clip can have.
pub const MAX_PLUGINS: usize = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginUse {
    /// The plugin's id ("qassa.echo").
    pub id: String,
    /// Its settings, in the plugin's order (missing ones take the plugin's defaults).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<f32>,
    /// Kept but switched off (to compare).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
}

pub fn validate_plugins(list: &[PluginUse]) -> Result<(), String> {
    if list.len() > MAX_PLUGINS {
        return Err(format!("a clip can have at most {MAX_PLUGINS} plugins"));
    }
    for p in list {
        if p.id.is_empty() || p.id.len() > 80 || p.values.len() > 16 || p.values.iter().any(|v| !v.is_finite()) {
            return Err("a plugin's settings are not right".into());
        }
    }
    Ok(())
}
