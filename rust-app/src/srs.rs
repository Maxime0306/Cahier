use std::fs;
use std::io::{Cursor, Write};

use chrono::{Duration, NaiveDate, Utc};
use rusqlite::{params, Connection};
use uuid::Uuid;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::models::{DeckType, RevisionDeck, SrsCardState};

/// Applique une révision SM-2 sur une carte de révision.
///
/// Qualités supportées :
/// - `0` : À revoir (échec, réinitialise les répétitions)
/// - `3` : Difficile
/// - `4` : Bien
/// - `5` : Facile
pub fn sm2_review(
    prev: Option<&SrsCardState>,
    deck_id: &str,
    card_index: usize,
    quality: u8,
    today: NaiveDate,
) -> SrsCardState {
    let q = quality.min(5);
    let mut repetitions = prev.map_or(0, |p| p.repetitions);
    let mut interval_days = prev.map_or(0, |p| p.interval_days);
    let mut ease_factor = prev.map_or(2.5, |p| p.ease_factor);
    let total_reviews = prev.map_or(0, |p| p.total_reviews) + 1;
    let total_correct = prev.map_or(0, |p| p.total_correct) + u32::from(q >= 3);

    if q < 3 {
        repetitions = 0;
        interval_days = 1;
    } else {
        repetitions += 1;
        interval_days = match repetitions {
            1 => 1,
            2 => 6,
            _ => ((interval_days as f64) * ease_factor).round().max(1.0) as u32,
        };
        if q == 5 && repetitions == 1 {
            interval_days = 4;
        }
    }

    let qf = q as f64;
    ease_factor = ease_factor + (0.1 - (5.0 - qf) * (0.08 + (5.0 - qf) * 0.02));
    if ease_factor < 1.3 {
        ease_factor = 1.3;
    }

    let due_date = today + Duration::days(i64::from(interval_days));

    SrsCardState {
        deck_id: deck_id.to_string(),
        card_index,
        repetitions,
        interval_days,
        ease_factor,
        due_date: due_date.format("%Y-%m-%d").to_string(),
        last_reviewed: today.format("%Y-%m-%d").to_string(),
        total_reviews,
        total_correct,
    }
}

/// Prévisualise l'intervalle (en jours) qu'aura la carte selon la qualité choisie.
pub fn preview_next_interval_days(prev: Option<&SrsCardState>, quality: u8) -> i32 {
    let today = Utc::now().date_naive();
    let next = sm2_review(prev, "preview", 0, quality, today);
    next.interval_days as i32
}

/// Formate un intervalle en jours pour affichage bouton (ex: `1 j`, `6 j`, `1 mois`).
pub fn format_interval_label(days: i32) -> String {
    if days <= 1 {
        "1 j".to_string()
    } else if days < 30 {
        format!("{days} j")
    } else {
        let months = (days as f32 / 30.0).round() as i32;
        format!("{months} mois")
    }
}

fn card_front_back(deck: &RevisionDeck, item: &serde_json::Value) -> (String, String) {
    if deck.deck_type == DeckType::Flashcards {
        let front = item
            .get("front")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        let back = item
            .get("back")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        (front, back)
    } else {
        let q = item
            .get("question")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let choices = item
            .get("choices")
            .and_then(|v| v.as_array())
            .cloned()
            .unwrap_or_default();
        let ans_idx = item
            .get("answer_index")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as usize;
        let expl = item
            .get("explanation")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim();
        let mut front = q.to_string();
        if !choices.is_empty() {
            front.push_str("<br><br>");
            for (i, c) in choices.iter().enumerate() {
                if let Some(txt) = c.as_str() {
                    let letter = (b'A' + (i as u8).min(25)) as char;
                    front.push_str(&format!("{letter}) {txt}<br>"));
                }
            }
        }
        let correct_txt = choices
            .get(ans_idx)
            .and_then(|v| v.as_str())
            .unwrap_or("");
        let back = if expl.is_empty() {
            correct_txt.to_string()
        } else {
            format!("{correct_txt}\n\n{expl}")
        };
        (front, back)
    }
}

fn clean_tsv_cell(s: &str) -> String {
    s.replace(['\t', '\r'], " ").replace('\n', "<br>")
}

/// Exporte un deck au format CSV/TSV directement importable dans Anki (`Recto\tVerso\tTags`).
pub fn export_deck_anki_csv(deck: &RevisionDeck) -> Vec<u8> {
    let mut out = String::new();
    let tag = deck
        .subject
        .trim()
        .replace(' ', "_")
        .replace([';', ','], "");
    for item in &deck.items {
        let (front, back) = card_front_back(deck, item);
        if front.is_empty() && back.is_empty() {
            continue;
        }
        out.push_str(&clean_tsv_cell(&front));
        out.push('\t');
        out.push_str(&clean_tsv_cell(&back));
        out.push('\t');
        out.push_str(&tag);
        out.push('\n');
    }
    out.into_bytes()
}

/// Exporte un deck au format natif Anki `.apkg` (archive ZIP contenant `collection.anki2` SQLite + `media`).
pub fn export_deck_anki_apkg(deck: &RevisionDeck) -> Result<Vec<u8>, String> {
    let tmp_path = std::env::temp_dir().join(format!("cahier_anki_{}.anki2", Uuid::new_v4()));
    let now_secs = Utc::now().timestamp();
    let now_ms = Utc::now().timestamp_millis();
    let model_id: i64 = 1_700_000_000_001;
    let deck_id: i64 = 1_700_000_000_101;

    let models_json = serde_json::json!({
        model_id.to_string(): {
            "id": model_id,
            "name": "Cahier Basic",
            "type": 0,
            "mod": now_secs,
            "usn": -1,
            "sortf": 0,
            "did": deck_id,
            "tmpls": [{
                "name": "Carte 1",
                "ord": 0,
                "qfmt": "{{Recto}}",
                "afmt": "{{FrontSide}}<hr id=answer>{{Verso}}",
                "bqfmt": "",
                "bafmt": "",
                "did": null
            }],
            "flds": [
                {"name": "Recto", "ord": 0, "sticky": false, "rtl": false, "font": "Arial", "size": 20},
                {"name": "Verso", "ord": 1, "sticky": false, "rtl": false, "font": "Arial", "size": 20}
            ],
            "css": ".card { font-family: -apple-system, sans-serif; font-size: 18px; text-align: center; }",
            "latexPre": "",
            "latexPost": ""
        }
    })
    .to_string();

    let decks_json = serde_json::json!({
        "1": {
            "id": 1,
            "name": "Default",
            "mod": now_secs,
            "usn": -1,
            "lrnToday": [0, 0],
            "revToday": [0, 0],
            "newToday": [0, 0],
            "timeToday": [0, 0],
            "collapsed": false,
            "desc": ""
        },
        deck_id.to_string(): {
            "id": deck_id,
            "name": format!("Cahier::{}::{}", deck.subject, deck.title),
            "mod": now_secs,
            "usn": -1,
            "lrnToday": [0, 0],
            "revToday": [0, 0],
            "newToday": [0, 0],
            "timeToday": [0, 0],
            "collapsed": false,
            "desc": "Exporté depuis Cahier"
        }
    })
    .to_string();

    let conf_json = serde_json::json!({
        "activeDecks": [1],
        "curDeck": deck_id,
        "newSpread": 0,
        "collapseTime": 1200,
        "timeLim": 0,
        "estTimes": true,
        "dueCounts": true,
        "curModel": model_id.to_string(),
        "nextPos": 1,
        "sortType": "noteFld",
        "sortBackwards": false
    })
    .to_string();

    let dconf_json = serde_json::json!({
        "1": {
            "id": 1,
            "name": "Default",
            "replayq": true,
            "lapse": {"leechFails": 8, "delays": [10], "minInt": 1, "leechAction": 0, "mult": 0},
            "rev": {"perDay": 200, "fuzz": 0.05, "ivlFct": 1, "maxIvl": 36500, "ease4": 1.3, "bury": true, "minSpace": 1},
            "timer": 0,
            "maxTaken": 60,
            "usn": 0,
            "new": {"perDay": 20, "delays": [1, 10], "separate": true, "ints": [1, 4, 7], "initialFactor": 2500, "bury": true, "order": 1},
            "mod": 0,
            "autoplay": true
        }
    })
    .to_string();

    {
        let conn = Connection::open(&tmp_path)
            .map_err(|e| format!("Erreur création SQLite Anki : {e}"))?;
        conn.execute_batch(
            "CREATE TABLE col (
                id integer PRIMARY KEY,
                crt integer NOT NULL,
                mod integer NOT NULL,
                scm integer NOT NULL,
                ver integer NOT NULL,
                dty integer NOT NULL,
                usn integer NOT NULL,
                ls integer NOT NULL,
                conf text NOT NULL,
                models text NOT NULL,
                decks text NOT NULL,
                dconf text NOT NULL,
                tags text NOT NULL
            );
            CREATE TABLE notes (
                id integer PRIMARY KEY,
                guid text NOT NULL,
                mid integer NOT NULL,
                mod integer NOT NULL,
                usn integer NOT NULL,
                tags text NOT NULL,
                flds text NOT NULL,
                sfld integer NOT NULL,
                csum integer NOT NULL,
                flags integer NOT NULL,
                data text NOT NULL
            );
            CREATE TABLE cards (
                id integer PRIMARY KEY,
                nid integer NOT NULL,
                did integer NOT NULL,
                ord integer NOT NULL,
                mod integer NOT NULL,
                usn integer NOT NULL,
                type integer NOT NULL,
                queue integer NOT NULL,
                due integer NOT NULL,
                ivl integer NOT NULL,
                factor integer NOT NULL,
                reps integer NOT NULL,
                lapses integer NOT NULL,
                left integer NOT NULL,
                odue integer NOT NULL,
                odid integer NOT NULL,
                flags integer NOT NULL,
                data text NOT NULL
            );
            CREATE TABLE revlog (
                id integer PRIMARY KEY,
                cid integer NOT NULL,
                usn integer NOT NULL,
                ease integer NOT NULL,
                ivl integer NOT NULL,
                lastIvl integer NOT NULL,
                factor integer NOT NULL,
                time integer NOT NULL,
                type integer NOT NULL
            );
            CREATE TABLE graves (
                usn integer NOT NULL,
                oid integer NOT NULL,
                type integer NOT NULL
            );",
        )
        .map_err(|e| format!("Erreur schéma SQLite Anki : {e}"))?;

        conn.execute(
            "INSERT INTO col (id, crt, mod, scm, ver, dty, usn, ls, conf, models, decks, dconf, tags)
             VALUES (1, ?1, ?2, ?2, 11, 0, 0, 0, ?3, ?4, ?5, ?6, '{}')",
            params![now_secs, now_ms, conf_json, models_json, decks_json, dconf_json],
        )
        .map_err(|e| format!("Erreur insertion col Anki : {e}"))?;

        let tag_str = format!(" {} ", deck.subject.replace(' ', "_"));
        for (idx, item) in deck.items.iter().enumerate() {
            let (front, back) = card_front_back(deck, item);
            if front.is_empty() && back.is_empty() {
                continue;
            }
            let nid = now_ms + (idx as i64) * 2 + 1;
            let cid = nid + 1;
            let guid = Uuid::new_v4().to_string();
            let flds = format!("{front}\x1f{back}");
            let csum = front.bytes().fold(0i64, |acc, b| (acc * 31 + b as i64) & 0x7fff_ffff);
            conn.execute(
                "INSERT INTO notes (id, guid, mid, mod, usn, tags, flds, sfld, csum, flags, data)
                 VALUES (?1, ?2, ?3, ?4, -1, ?5, ?6, 0, ?7, 0, '')",
                params![nid, guid, model_id, now_secs, tag_str, flds, csum],
            )
            .map_err(|e| format!("Erreur insertion note Anki : {e}"))?;

            conn.execute(
                "INSERT INTO cards (id, nid, did, ord, mod, usn, type, queue, due, ivl, factor, reps, lapses, left, odue, odid, flags, data)
                 VALUES (?1, ?2, ?3, 0, ?4, -1, 0, 0, ?5, 0, 2500, 0, 0, 0, 0, 0, 0, '')",
                params![cid, nid, deck_id, now_secs, (idx + 1) as i64],
            )
            .map_err(|e| format!("Erreur insertion card Anki : {e}"))?;
        }
    }

    let db_bytes = fs::read(&tmp_path).map_err(|e| format!("Erreur lecture SQLite Anki : {e}"))?;
    let _ = fs::remove_file(&tmp_path);

    let mut zip_buf = Cursor::new(Vec::new());
    {
        let mut zip = ZipWriter::new(&mut zip_buf);
        let opts = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
        zip.start_file("collection.anki2", opts)
            .map_err(|e| e.to_string())?;
        zip.write_all(&db_bytes).map_err(|e| e.to_string())?;
        zip.start_file("media", opts).map_err(|e| e.to_string())?;
        zip.write_all(b"{}").map_err(|e| e.to_string())?;
        zip.finish().map_err(|e| e.to_string())?;
    }

    Ok(zip_buf.into_inner())
}
