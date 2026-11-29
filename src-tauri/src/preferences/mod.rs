use std::{env, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use tauri::AppHandle;
use thiserror::Error;

use crate::preferences::applier::ApplierError;

pub mod applier;

#[derive(Debug, Error)]
pub enum PreferencesError {
    #[error("Couldn't parse preferences")]
    ParsingPreferences(#[from] serde_json::Error),
    #[error("Couldn't read preferences file")]
    ReadingPreferencesFile(#[from] std::io::Error),
    #[error("Couldn't save preferences")]
    WrittingPreferencesFile(#[source] tokio::io::Error),
    #[error("Couldn't apply preferences")]
    ApplyingPreferences(#[from] ApplierError),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    categories: Vec<Category>,
}

impl Default for Preferences {
    fn default() -> Self {
        let global = Category {
            id: "global".to_string(),
            label: "Global".to_string(),
            parameters: vec![
                Parameter {
                    id: ParameterId::StartAppOnOsStart,
                    label: "Start app on OS start".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::StartPacServerOnAppStart,
                    label: "Start proxy pac server when app start".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::StartProxyServerOnAppStart,
                    label: "Start proxy server when app start".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::MinimizeToTaskbar,
                    label: "Minimize to taskbar on minimize".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::SetSystemHttpEnvVarToRsProxyFacade,
                    label: "Force system to use exposed proxy pac when server is started".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::ForceSystemToUseExposedProxyPac,
                    label: "Set system proxy env vars when proxy server starts".to_string(),
                    value: ParameterValue::Bool(false),
                },
            ],
        };
        Self {
            categories: vec![global],
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
    id: String,
    label: String,
    parameters: Vec<Parameter>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    id: ParameterId,
    label: String,
    #[serde(flatten)]
    value: ParameterValue,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParameterId {
    StartProxyServerOnAppStart,
    StartPacServerOnAppStart,
    StartAppOnOsStart,
    MinimizeToTaskbar,
    SetSystemHttpEnvVarToRsProxyFacade,
    ForceSystemToUseExposedProxyPac,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "type", content = "value")]
pub enum ParameterValue {
    Bool(bool),
    Array(Vec<String>),
}

fn preferences_dir() -> io::Result<PathBuf> {
    let home = env::home_dir()
        .filter(|path| path.is_absolute())
        .ok_or_else(|| io::Error::other("Dossier personnel introuvable"))?;

    Ok(home.join(".rsproxyfacade"))
}

pub fn load_preferences() -> Result<Preferences, PreferencesError> {
    let path = preferences_dir()?.join("settings.json");

    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(Preferences::default());
        }
        Err(err) => return Err(err.into()),
    };

    Ok(serde_json::from_slice::<Preferences>(&bytes)?)
}

pub async fn save_preferences(app: &AppHandle, preferences: &Preferences) -> Result<(), PreferencesError> {
    let dir = preferences_dir()?;
    let json = serde_json::to_vec_pretty(preferences)?;
    tokio::fs::create_dir_all(&dir).await?;

    applier::apply_preferences(app, preferences).await?;

    tokio::fs::write(dir.join("settings.json"), json)
        .await
        .map_err(|err| PreferencesError::WrittingPreferencesFile(err))
}
