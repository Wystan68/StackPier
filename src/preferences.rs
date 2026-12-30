use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(rename = "zh-CN")]
    Chinese,
    #[serde(rename = "en")]
    English,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Preferences {
    pub language: Language,
    pub font_size: u8,
    pub terminal_size: u8,
}
impl Default for Preferences {
    fn default() -> Self {
        Self {
            language: Language::Chinese,
            font_size: 13,
            terminal_size: 13,
        }
    }
}
impl Preferences {
    pub fn english(self) -> bool {
        self.language == Language::English
    }
    pub fn label(self, zh: &'static str, en: &'static str) -> &'static str {
        if self.english() { en } else { zh }
    }
    fn validate(self) -> Result<()> {
        ensure!(
            (11..=17).contains(&self.font_size) && (10..=26).contains(&self.terminal_size),
            "Invalid font size"
        );
        Ok(())
    }
    pub fn load(path: &Path) -> Result<Self> {
        if !path.try_exists()? {
            return Ok(Self::default());
        }
        let prefs: Self = serde_json::from_slice(&std::fs::read(path)?)?;
        prefs.validate()?;
        Ok(prefs)
    }
    pub fn save(self, path: &Path) -> Result<()> {
        self.validate()?;
        let dir = path.parent().unwrap();
        std::fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer_pretty(&mut file, &self)?;
        file.persist(path)?;
        Ok(())
    }
}
#[test]
fn preferences_round_trip() -> Result<()> {
    let root = tempfile::tempdir()?;
    let file = root.path().join("preferences.json");
    assert_eq!(Preferences::load(&file)?, Preferences::default());
    let prefs: Preferences =
        serde_json::from_str(r#"{"language":"en","fontSize":17,"terminalSize":21}"#)?;
    assert!(prefs.english());
    prefs.save(&file)?;
    assert!(
        Preferences {
            terminal_size: 0,
            ..prefs
        }
        .save(&file)
        .is_err()
    );
    assert_eq!(Preferences::load(&file)?, prefs);
    assert!(serde_json::from_str::<Preferences>(r#"{"language":"invalid"}"#).is_err());
    Ok(())
}
