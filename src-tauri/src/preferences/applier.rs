use tauri::AppHandle;
use tauri_plugin_autostart::ManagerExt;
use thiserror::Error;

use crate::preferences::{Parameter, ParameterId, ParameterValue, Preferences};

#[derive(Debug, Error)]
pub enum ApplierError {
    #[error("Couldn't apply autostart setting")]
    AutoStart(#[from] tauri_plugin_autostart::Error),
}

pub async fn apply_preferences(app: &AppHandle, preferences: &Preferences) -> Result<(), ApplierError> {
    for Parameter { id, value, .. } in preferences.categories.iter().flat_map(|c| &c.parameters) {
        if let ParameterId::StartAppOnOsStart = id
            && let ParameterValue::Bool(v) = value
        {
            apply_autostart(v, &app)?;
        }
    }
    Ok(())
}

fn apply_autostart(enabled: &bool, app: &AppHandle) -> Result<(), ApplierError> {
    let autostart = app.autolaunch();

    if autostart.is_enabled()? == *enabled {
        return Ok(());
    }

    if *enabled {
        autostart.enable()?;
    } else {
        autostart.disable()?;
    }

    Ok(())
}
