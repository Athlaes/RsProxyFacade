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
    #[error("Invalid value type for preference {0:?}")]
    InvalidType(ParameterId),
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Preferences {
    pub categories: Vec<Category>,
}

impl Preferences {
    pub fn minimize_to_tray(&self) -> bool {
        self.enabled(ParameterId::MinimizeToTray)
    }

    pub fn enabled(&self, id: ParameterId) -> bool {
        self.categories
            .iter()
            .filter(|category| category.id == "global")
            .flat_map(|category| &category.parameters)
            .any(|p| p.id == id && matches!(p.value, ParameterValue::Bool(true)))
    }
}

impl Default for Preferences {
    fn default() -> Self {
        let global = Category {
            id: "global".to_string(),
            label: "General".to_string(),
            parameters: vec![
                Parameter {
                    id: ParameterId::StartAppOnOsStart,
                    label: "Launch the app at sign-in".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::StartPacServerOnAppStart,
                    label: "Start the PAC server when the app opens".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::StartProxyServerOnAppStart,
                    label: "Start the proxy server when the app opens".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::MinimizeToTray,
                    label: "Minimize to the system tray".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::SetSystemHttpEnvVarToRsProxyFacade,
                    label: "Set HTTP_PROXY and HTTPS_PROXY to the local proxy while it runs".to_string(),
                    value: ParameterValue::Bool(false),
                },
                Parameter {
                    id: ParameterId::ForceSystemToUseExposedProxyPac,
                    label: "Use the local PAC script in system proxy settings while the PAC server runs".to_string(),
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
    pub id: String,
    pub label: String,
    pub parameters: Vec<Parameter>,
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Parameter {
    pub id: ParameterId,
    pub label: String,
    #[serde(flatten)]
    pub value: ParameterValue,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ParameterId {
    StartProxyServerOnAppStart,
    StartPacServerOnAppStart,
    StartAppOnOsStart,
    MinimizeToTray,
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

pub fn load_preferences() -> Result<Option<Preferences>, PreferencesError> {
    read_preferences(&preferences_dir()?.join("settings.json"))
}

fn read_preferences(path: &std::path::Path) -> Result<Option<Preferences>, PreferencesError> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(None);
        }
        Err(err) => return Err(err.into()),
    };

    merge_saved_preferences(serde_json::from_slice(&bytes)?).map(Some)
}

fn merge_saved_preferences(saved: Preferences) -> Result<Preferences, PreferencesError> {
    let mut current = Preferences::default();
    for saved in saved.categories.into_iter().flat_map(|category| category.parameters) {
        if let Some(parameter) = current
            .categories
            .iter_mut()
            .flat_map(|category| &mut category.parameters)
            .find(|parameter| parameter.id == saved.id)
        {
            if std::mem::discriminant(&parameter.value) != std::mem::discriminant(&saved.value) {
                return Err(PreferencesError::InvalidType(saved.id));
            }
            parameter.value = saved.value;
        }
    }
    Ok(current)
}

pub async fn save_preferences(app: &AppHandle, preferences: &Preferences) -> Result<(), PreferencesError> {
    let dir = preferences_dir()?;
    let json = serde_json::to_vec_pretty(preferences)?;
    tokio::fs::create_dir_all(&dir).await?;

    applier::apply_preferences(app, preferences)?;

    tokio::fs::write(dir.join("settings.json"), json)
        .await
        .map_err(PreferencesError::WrittingPreferencesFile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_missing_corrupt_and_saved_preferences() {
        let path = std::env::temp_dir().join(format!("rs-proxy-settings-{}.json", std::process::id()));
        assert!(read_preferences(&path).unwrap().is_none());
        std::fs::write(&path, "{").unwrap();
        assert!(matches!(
            read_preferences(&path),
            Err(PreferencesError::ParsingPreferences(_))
        ));
        let mut saved = Preferences::default();
        let tray = saved.categories[0]
            .parameters
            .iter_mut()
            .find(|p| p.id == ParameterId::MinimizeToTray)
            .unwrap();
        tray.value = ParameterValue::Bool(true);
        std::fs::write(&path, serde_json::to_vec(&saved).unwrap()).unwrap();
        let result = read_preferences(&path);
        std::fs::remove_file(path).unwrap();
        assert!(result.unwrap().unwrap().minimize_to_tray());
    }
    #[test]
    fn merges_saved_values_with_current_catalogue() {
        let mut saved = Preferences::default();
        saved.categories[0]
            .parameters
            .retain(|p| p.id == ParameterId::StartAppOnOsStart);
        let parameter = &mut saved.categories[0].parameters[0];
        parameter.label = "Old label".into();
        parameter.value = ParameterValue::Bool(true);

        let merged = merge_saved_preferences(saved).unwrap();
        let mut expected = Preferences::default();
        let parameter = expected.categories[0]
            .parameters
            .iter_mut()
            .find(|p| p.id == ParameterId::StartAppOnOsStart)
            .unwrap();
        parameter.value = ParameterValue::Bool(true);
        assert_eq!(
            serde_json::to_value(merged).unwrap(),
            serde_json::to_value(expected).unwrap()
        );
    }

    #[test]
    fn rejects_wrong_saved_value_type() {
        let mut saved = Preferences::default();
        saved.categories[0].parameters[0].value = ParameterValue::Array(vec![]);
        assert!(matches!(
            merge_saved_preferences(saved),
            Err(PreferencesError::InvalidType(_))
        ));
    }
}
