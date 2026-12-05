use std::fs;
use std::io::Write;
use std::path::Path;
use std::process::Command;

use chrono::Utc;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

fn add_dir_to_zip<W: Write + std::io::Seek>(
    zip: &mut ZipWriter<W>,
    base_dir: &Path,
    rel_root: &str,
    opts: SimpleFileOptions,
    count: &mut usize,
) -> Result<(), String> {
    if !base_dir.exists() {
        return Ok(());
    }
    let entries = fs::read_dir(base_dir).map_err(|e| e.to_string())?;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let rel = if rel_root.is_empty() {
            name_str.to_string()
        } else {
            format!("{rel_root}/{name_str}")
        };
        if path.is_dir() {
            if name_str == ".git" {
                continue;
            }
            add_dir_to_zip(zip, &path, &rel, opts, count)?;
        } else if path.is_file() {
            zip.start_file(&rel, opts).map_err(|e| e.to_string())?;
            let bytes = fs::read(&path).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
            *count += 1;
        }
    }
    Ok(())
}

/// Exporte une sauvegarde complète du cahier (`notes/`, `assets/`, `settings.json`, `index.db`) en `.zip`.
pub fn export_full_backup_zip(data_dir: &Path, dest_zip: &Path) -> Result<usize, String> {
    if let Some(parent) = dest_zip.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Création dossier impossible : {e}"))?;
    }
    let file = fs::File::create(dest_zip).map_err(|e| format!("Création ZIP impossible : {e}"))?;
    let mut zip = ZipWriter::new(file);
    let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let mut count = 0usize;

    add_dir_to_zip(&mut zip, &data_dir.join("notes"), "notes", opts, &mut count)?;
    add_dir_to_zip(&mut zip, &data_dir.join("assets"), "assets", opts, &mut count)?;
    add_dir_to_zip(&mut zip, &data_dir.join("trash"), "trash", opts, &mut count)?;

    for single in ["settings.json", "index.db"] {
        let p = data_dir.join(single);
        if p.is_file() {
            zip.start_file(single, opts).map_err(|e| e.to_string())?;
            let bytes = fs::read(&p).map_err(|e| e.to_string())?;
            zip.write_all(&bytes).map_err(|e| e.to_string())?;
            count += 1;
        }
    }

    zip.finish().map_err(|e| e.to_string())?;
    Ok(count)
}

fn copy_dir_recursive(src: &Path, dst: &Path, count: &mut usize) -> Result<(), String> {
    if !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(dst).map_err(|e| format!("Création dossier sync impossible : {e}"))?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())?.flatten() {
        let p = entry.path();
        let target = dst.join(entry.file_name());
        if p.is_dir() {
            if entry.file_name() == ".git" {
                continue;
            }
            copy_dir_recursive(&p, &target, count)?;
        } else if p.is_file() {
            fs::copy(&p, &target).map_err(|e| format!("Copie sync impossible : {e}"))?;
            *count += 1;
        }
    }
    Ok(())
}

/// Synchronise les notes, schémas/médias et réglages vers un dossier cloud (Nextcloud / Syncthing / USB).
pub fn sync_to_folder(data_dir: &Path, target_dir: &Path) -> Result<usize, String> {
    fs::create_dir_all(target_dir).map_err(|e| format!("Dossier cible inaccessible : {e}"))?;
    let mut count = 0usize;
    copy_dir_recursive(&data_dir.join("notes"), &target_dir.join("notes"), &mut count)?;
    copy_dir_recursive(&data_dir.join("assets"), &target_dir.join("assets"), &mut count)?;
    let settings = data_dir.join("settings.json");
    if settings.is_file() {
        fs::copy(&settings, target_dir.join("settings.json"))
            .map_err(|e| format!("Copie settings.json impossible : {e}"))?;
        count += 1;
    }
    Ok(count)
}

/// Initialise un dépôt Git local dans `data_dir` si absent et crée un commit horodaté (puis `git push` si remote configuré).
pub fn git_snapshot_data_dir(data_dir: &Path) -> Result<String, String> {
    if !data_dir.join(".git").exists() {
        let init = Command::new("git")
            .arg("init")
            .current_dir(data_dir)
            .output()
            .map_err(|e| format!("Git introuvable : {e}"))?;
        if !init.status.success() {
            return Err(format!(
                "git init a échoué : {}",
                String::from_utf8_lossy(&init.stderr)
            ));
        }
    }

    let gitignore_path = data_dir.join(".gitignore");
    if !gitignore_path.exists() {
        let _ = fs::write(&gitignore_path, "index.db-wal\nindex.db-shm\nexports/\n");
    }

    let add = Command::new("git")
        .args(["add", "-A"])
        .current_dir(data_dir)
        .output()
        .map_err(|e| format!("git add échoué : {e}"))?;
    if !add.status.success() {
        return Err(format!(
            "git add a échoué : {}",
            String::from_utf8_lossy(&add.stderr)
        ));
    }

    let msg = format!("Cahier snapshot {}", Utc::now().format("%Y-%m-%d %H:%M:%S"));
    let commit = Command::new("git")
        .args(["commit", "-m", &msg])
        .current_dir(data_dir)
        .output()
        .map_err(|e| format!("git commit échoué : {e}"))?;

    let stdout = String::from_utf8_lossy(&commit.stdout);
    let stderr = String::from_utf8_lossy(&commit.stderr);
    if !commit.status.success() {
        if stdout.contains("nothing to commit") || stderr.contains("nothing to commit") {
            return Ok("Déjà à jour (aucun changement à committer).".to_string());
        }
        return Err(format!("git commit : {stderr} {stdout}"));
    }

    let remotes = Command::new("git")
        .arg("remote")
        .current_dir(data_dir)
        .output();
    if let Ok(r) = remotes {
        if !String::from_utf8_lossy(&r.stdout).trim().is_empty() {
            if let Ok(push) = Command::new("git")
                .arg("push")
                .current_dir(data_dir)
                .output()
            {
                if push.status.success() {
                    return Ok("Snapshot Git créé et poussé sur le dépôt distant.".to_string());
                }
            }
        }
    }

    Ok("Snapshot Git local enregistré.".to_string())
}
