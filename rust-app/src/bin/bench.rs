use std::env;
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use cahier_core::exporter::{
    export_docx, export_html, export_markdown, export_pdf, export_txt,
};
use cahier_core::models::{
    DetailLevel, NoteCreate, NoteKind, NoteUpdate, PromptAction, PromptRequest,
};
use cahier_core::prompt_builder::build_prompt;
use cahier_core::storage::Storage;

const TINY_PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0,
    0, 0, 31, 21, 196, 137, 0, 0, 0, 11, 73, 68, 65, 84, 120, 156, 99, 96, 0, 2, 0, 0, 5, 0, 1, 13,
    10, 45, 180, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn peak_rss_mb() -> f64 {
    if let Ok(status) = fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            if let Some(rest) = line.strip_prefix("VmHWM:") {
                let kb: f64 = rest
                    .split_whitespace()
                    .next()
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(0.0);
                return kb / 1024.0;
            }
        }
    }
    0.0
}

fn percentile_ms(sorted_ms: &[f64], p: f64) -> f64 {
    if sorted_ms.is_empty() {
        return 0.0;
    }
    let idx = ((sorted_ms.len() as f64 - 1.0) * p).round() as usize;
    sorted_ms[idx.min(sorted_ms.len() - 1)]
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: cahier-bench <dataset_dir>");
        std::process::exit(1);
    }
    let data_dir = PathBuf::from(&args[1]);
    let db_file = data_dir.join("index.db");
    let _ = fs::remove_file(&db_file);

    // 1. Cold startup + FTS5 reindex (200 notes)
    let t0 = Instant::now();
    let storage = Storage::new(data_dir.clone()).expect("Storage init");
    let indexed = storage.reindex_all().unwrap_or(0);
    let startup_ms = t0.elapsed().as_secs_f64() * 1000.0;

    // 2. FTS5 search latency (100 queries)
    let queries = [
        "algorithme complexite",
        "matrice determinant",
        "reseau tcp",
        "jointure sql",
        "derivee integrale",
        "graphe dijkstra",
        "automate kleene",
        "logique predicat",
        "architecture systeme",
        "tri fusion",
    ];
    let mut search_times = Vec::with_capacity(100);
    let mut total_hits = 0usize;
    for i in 0..100 {
        let q = queries[i % queries.len()];
        let ts = Instant::now();
        let hits = storage.search_notes(q, 30).unwrap_or_default();
        search_times.push(ts.elapsed().as_secs_f64() * 1000.0);
        total_hits += hits.len();
    }
    search_times.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let search_mean_ms = search_times.iter().sum::<f64>() / search_times.len() as f64;
    let search_p95_ms = percentile_ms(&search_times, 0.95);

    // 3. CRUD Markdown (50 notes: create + read + update + delete)
    let t_crud = Instant::now();
    let mut created_ids = Vec::with_capacity(50);
    for i in 0..50 {
        let created = storage
            .create_note(&NoteCreate {
                title: format!("Bench Note {i}"),
                subject: "BenchSubject".to_string(),
                content: format!("# Bench {i}\n\nComplexité $O(n \\log n)$.\n\n```python\nx = {i}\n```\n"),
                tags: vec!["bench".to_string()],
                kind: NoteKind::Cours,
            })
            .expect("create");
        let _ = storage.get_note(&created.id).expect("read");
        let _ = storage
            .update_note(
                &created.id,
                &NoteUpdate {
                    content: Some(format!("# Bench {i} updated\n\nContenu mis à jour.")),
                    ..Default::default()
                },
            )
            .expect("update");
        created_ids.push(created.id);
    }
    for id in created_ids {
        let _ = storage.delete_note(&id).expect("delete");
    }
    let crud_50_ms = t_crud.elapsed().as_secs_f64() * 1000.0;

    // 4. Multi-course prompt generation (10 courses x 100 iterations)
    let all_notes = storage.list_notes(None).unwrap_or_default();
    let sample_notes: Vec<_> = all_notes
        .iter()
        .take(10)
        .filter_map(|m| storage.get_note(&m.id).ok().flatten())
        .collect();
    let sample_ids: Vec<String> = sample_notes.iter().map(|n| n.id.clone()).collect();
    let req = PromptRequest {
        note_ids: sample_ids,
        actions: vec![PromptAction::Summary, PromptAction::Flashcards, PromptAction::Qcm],
        detail_level: DetailLevel::Standard,
        study_level: "BUT Informatique".to_string(),
        ..Default::default()
    };
    let t_prompt = Instant::now();
    let mut last_prompt_len = 0usize;
    for _ in 0..100 {
        let resp = build_prompt(&req, &sample_notes);
        last_prompt_len = resp.char_count;
    }
    let prompt_100_ms = t_prompt.elapsed().as_secs_f64() * 1000.0;

    // 5. Export multi-format (PDF, DOCX, HTML, MD, TXT) with embedded PNG
    let png_name = storage.save_drawing_png(TINY_PNG).expect("png");
    let mut export_note = sample_notes[0].clone();
    export_note.content.push_str(&format!("\n![Schéma](/api/assets/{png_name})\n"));
    let t_exp = Instant::now();
    let pdf_bytes = export_pdf(&export_note, &storage).expect("pdf");
    let docx_bytes = export_docx(&export_note, &storage).expect("docx");
    let html_bytes = export_html(&export_note, &storage);
    let md_bytes = export_markdown(&export_note);
    let txt_bytes = export_txt(&export_note);
    let export_all_ms = t_exp.elapsed().as_secs_f64() * 1000.0;
    let _ = storage.delete_asset(&png_name);

    let rss_mb = peak_rss_mb();

    let out = serde_json::json!({
        "engine": "Rust + Slint (cahier_core)",
        "indexed_notes": indexed,
        "startup_reindex_ms": startup_ms,
        "search_mean_ms": search_mean_ms,
        "search_p95_ms": search_p95_ms,
        "search_total_hits": total_hits,
        "crud_50_notes_ms": crud_50_ms,
        "prompt_100x10_ms": prompt_100_ms,
        "prompt_chars": last_prompt_len,
        "export_all_ms": export_all_ms,
        "export_sizes": {
            "pdf": pdf_bytes.len(),
            "docx": docx_bytes.len(),
            "html": html_bytes.len(),
            "md": md_bytes.len(),
            "txt": txt_bytes.len()
        },
        "peak_rss_mb": rss_mb
    });
    println!("{}", serde_json::to_string_pretty(&out).unwrap());
}
