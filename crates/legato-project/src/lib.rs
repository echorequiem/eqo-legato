//! # legato-project
//!
//! Kullanıcı ayarları ([`Settings`]) ve `.legato` proje dosyası.
//! Uygulama ve komut satırı aynı ayarları ve aynı proje biçimini kullanır:
//! uygulamada kaydedilen proje komut satırından birebir aynı videoyu üretir.

pub mod settings;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use legato_export::VideoFormat;
pub use settings::{Aspect, FRAME_RATES, RESOLUTIONS, Settings, TextAlign, Theme};

/// Proje dosyası uzantısı.
pub const EXTENSION: &str = "legato";
/// Biçim sürümü; ileride değişirse eski dosyalar dönüştürülerek açılır.
const FORMAT_VERSION: u32 = 1;

#[derive(Debug, thiserror::Error)]
pub enum ProjectError {
    #[error("proje dosyası okunamadı / yazılamadı: {0}")]
    Io(#[from] std::io::Error),
    #[error("proje dosyası bozuk: {0}")]
    Json(#[from] serde_json::Error),
    #[error("bu proje Eqo Legato'nun daha yeni bir sürümüyle kaydedilmiş (biçim {0})")]
    TooNew(u32),
    #[error("projedeki eser dosyası bulunamadı: {0}")]
    MissingInput(PathBuf),
}

/// Bir Eqo Legato projesi: eser dosyası + bütün ayarlar.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Project {
    /// Biçim sürümü.
    pub legato: u32,
    /// MIDI / MusicXML dosyası.
    pub input: PathBuf,
    pub settings: Settings,
}

impl Project {
    #[must_use]
    pub fn new(input: PathBuf, settings: Settings) -> Self {
        Self { legato: FORMAT_VERSION, input, settings }
    }

    /// Projeyi JSON olarak kaydeder. Önce geçici dosyaya yazılıp sonra yerine
    /// taşınır: yazma yarıda kesilirse eski proje bozulmaz.
    pub fn save(&self, path: &Path) -> Result<(), ProjectError> {
        let json = serde_json::to_string_pretty(self)?;
        let tmp = path.with_extension("legato.tmp");
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, path)?;
        Ok(())
    }

    /// Projeyi açar. Dosya yolları bulunamazsa (proje başka bir bilgisayara ya
    /// da klasöre taşınmışsa) proje dosyasının yanında aynı adla aranır.
    pub fn load(path: &Path) -> Result<Self, ProjectError> {
        let text = std::fs::read_to_string(path)?;
        let mut project: Self = serde_json::from_str(text.trim_start_matches('\u{feff}'))?;
        if project.legato > FORMAT_VERSION {
            return Err(ProjectError::TooNew(project.legato));
        }
        let dir = path.parent().unwrap_or(Path::new("."));
        project.input = locate(&project.input, dir).ok_or_else(|| ProjectError::MissingInput(project.input.clone()))?;
        // Görsel ve ses bulunamazsa proje yine açılır; yalnızca o öğe kaldırılır.
        let s = &mut project.settings;
        s.background = s.background.as_deref().and_then(|p| locate(p, dir));
        s.audio = s.audio.as_deref().and_then(|p| locate(p, dir));
        Ok(project)
    }
}

/// Dosyayı önce kayıtlı yolunda, sonra proje klasöründe (göreli ya da aynı adla) arar.
fn locate(path: &Path, project_dir: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let relative = project_dir.join(path);
    if relative.is_file() {
        return Some(relative);
    }
    let by_name = project_dir.join(path.file_name()?);
    by_name.is_file().then_some(by_name)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn save_and_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let input = dir.path().join("eser.musicxml");
        std::fs::write(&input, "<score-partwise/>").unwrap();
        let settings = Settings { title: "Ölümsüz Çığlık".into(), audio_offset: -1.25, ..Settings::default() };
        let project = Project::new(input, settings);

        let path = dir.path().join("deneme.legato");
        project.save(&path).unwrap();
        assert_eq!(Project::load(&path).unwrap(), project);
    }

    #[test]
    fn moved_project_finds_files_by_name() {
        let old = tempfile::tempdir().unwrap();
        let new = tempfile::tempdir().unwrap();
        std::fs::write(new.path().join("eser.mid"), b"MThd").unwrap();
        std::fs::write(new.path().join("kapak.jpg"), b"jpg").unwrap();
        let settings = Settings {
            background: Some(old.path().join("kapak.jpg")),
            audio: Some(old.path().join("yok.mp3")),
            ..Settings::default()
        };
        let project = Project::new(old.path().join("eser.mid"), settings);
        let path = new.path().join("p.legato");
        project.save(&path).unwrap();

        let loaded = Project::load(&path).unwrap();
        assert_eq!(loaded.input, new.path().join("eser.mid"));
        assert_eq!(loaded.settings.background, Some(new.path().join("kapak.jpg")));
        assert_eq!(loaded.settings.audio, None); // bulunamayan ses sessizce kaldırılır
    }

    #[test]
    fn old_files_get_defaults_and_bad_files_are_errors() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("e.mid"), b"MThd").unwrap();
        let path = dir.path().join("eski.legato");
        std::fs::write(&path, r#"{"legato":1,"input":"e.mid","settings":{"fps":30}}"#).unwrap();
        let p = Project::load(&path).unwrap();
        assert_eq!(p.settings.fps, 30);
        assert!((p.settings.audio_volume - 1.0).abs() < f32::EPSILON);

        std::fs::write(&path, "{bozuk").unwrap();
        assert!(matches!(Project::load(&path), Err(ProjectError::Json(_))));
        std::fs::write(&path, r#"{"legato":99,"input":"e.mid","settings":{}}"#).unwrap();
        assert!(matches!(Project::load(&path), Err(ProjectError::TooNew(99))));
    }
}
