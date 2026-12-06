use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Instant;

use chrono::Utc;
use uuid::Uuid;

/// Enregistreur audio local (PipeWire `pw-record` avec repli `ffmpeg`).
pub struct AudioRecorder {
    child: Option<Child>,
    pub output_path: Option<PathBuf>,
    pub filename: Option<String>,
    started_at: Option<Instant>,
}

impl Default for AudioRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioRecorder {
    pub fn new() -> Self {
        Self {
            child: None,
            output_path: None,
            filename: None,
            started_at: None,
        }
    }

    pub fn is_recording(&self) -> bool {
        self.child.is_some()
    }

    pub fn elapsed_secs(&self) -> u64 {
        self.started_at.map_or(0, |s| s.elapsed().as_secs())
    }

    /// Démarre un mémo vocal dans `assets_dir` et retourne le nom de fichier créé.
    pub fn start(&mut self, assets_dir: &Path) -> Result<String, String> {
        if self.is_recording() {
            return Err("Un enregistrement est déjà en cours.".to_string());
        }
        fs::create_dir_all(assets_dir).map_err(|e| e.to_string())?;
        let stamp = Utc::now().format("%Y%m%d-%H%M%S");
        let short = &Uuid::new_v4().simple().to_string()[..6];
        let filename = format!("memo-{stamp}-{short}.wav");
        let path = assets_dir.join(&filename);

        let child = Command::new("pw-record")
            .args(["--format", "s16", "--rate", "44100", "--channels", "1"])
            .arg(&path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| {
                Command::new("ffmpeg")
                    .args(["-y", "-f", "pulse", "-i", "default", "-ac", "1", "-ar", "44100"])
                    .arg(&path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            })
            .map_err(|_| {
                "Aucun outil d'enregistrement audio trouvé (`pw-record` ou `ffmpeg`).".to_string()
            })?;

        self.child = Some(child);
        self.output_path = Some(path);
        self.filename = Some(filename.clone());
        self.started_at = Some(Instant::now());
        Ok(filename)
    }

    /// Arrête l'enregistrement proprement et retourne `(nom_fichier, durée_secondes)`.
    pub fn stop(&mut self) -> Option<(String, u64)> {
        let mut child = self.child.take()?;
        let elapsed = self.elapsed_secs().max(1);
        let pid = child.id().to_string();
        let _ = Command::new("kill").args(["-INT", &pid]).status();
        std::thread::sleep(std::time::Duration::from_millis(120));
        if let Ok(None) = child.try_wait() {
            let _ = child.kill();
            let _ = child.wait();
        }
        self.started_at = None;
        let fname = self.filename.take()?;
        let path = self.output_path.take()?;
        if path.exists() && fs::metadata(&path).map(|m| m.len() > 44).unwrap_or(false) {
            Some((fname, elapsed))
        } else {
            let _ = fs::remove_file(&path);
            None
        }
    }
}

/// Lance la lecture d'un fichier audio attaché à une note (Linux & Windows).
pub fn play_audio_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("Fichier audio introuvable.".to_string());
    }
    #[cfg(target_os = "linux")]
    {
        let spawned = Command::new("pw-play")
            .arg(path)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .or_else(|_| {
                Command::new("ffplay")
                    .args(["-nodisp", "-autoexit"])
                    .arg(path)
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .spawn()
            });
        if spawned.is_ok() {
            return Ok(());
        }
    }

    open::that(path).map_err(|e| format!("Impossible de lire le mémo vocal : {e}"))
}
