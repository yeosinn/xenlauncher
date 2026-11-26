use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Default)]
pub struct FrameSample {
    pub fps: f64,
    pub frame_ms: f64,
    pub preparing_ms: f64,
    pub copies_ms: f64,
    pub textures_ms: f64,
    pub gpu_ms: f64,
    pub copy_back_ms: f64,
    pub draws: u64,
    pub dropped_pipeline: u64,
    pub being_made: u64,
    pub dropped_indirect: u64,
    pub heap_buffers_ms: f64,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct UntranslatedShader {
    pub stage: String,
    pub hash: String,
    pub error: String,
    pub warmable: bool,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct RefusedPso {
    pub shaders: String,
    pub error: String,
    pub details: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct LogSummary {
    pub file_name: String,
    pub total_lines: usize,
    pub samples: Vec<FrameSample>,
    pub avg_fps: f64,
    pub min_fps: f64,
    pub max_fps: f64,
    pub gameplay_samples_count: usize,
    pub gameplay_avg_fps: f64,
    pub gameplay_min_fps: f64,
    pub gameplay_max_fps: f64,
    pub avg_frame_ms: f64,
    pub avg_copies_ms: f64,
    pub avg_heap_buffers_ms: f64,
    pub avg_heap_textures_ms: f64,
    pub avg_gpu_ms: f64,
    pub avg_copy_back_ms: f64,
    pub peak_vram_used_mb: u64,
    pub min_vram_budget_mb: u64,
    pub peak_shared_mb: u64,
    pub min_free_ram_mb: u64,
    pub min_commit_left_mb: u64,
    pub peak_ram_load_percent: Option<u64>,
    pub card_buffers_min_kb: Option<u64>,
    pub card_buffers_max_mb: Option<u64>,
    pub avg_thin_ms: f64,
    pub peak_card_copies_mb: u64,
    pub texture_oom_warnings: u64,
    pub early_pipelines_total: Option<u64>,
    pub early_pipelines_started_max: u64,
    pub max_dropped_pipeline: u64,
    pub max_dropped_indirect: u64,
    pub untracked_snapshots_ms: f64,
    pub card_cpu_snapshot_mb: f64,
    pub card_wait_ms: f64,
    pub suggested_fix: Option<String>,
    pub crash_detected: bool,
    pub crash_log_path: Option<String>,
    pub crash_dump_path: Option<String>,
    pub crash_reason: Option<String>,
    pub engine_warnings: Vec<String>,
    pub untranslated_shaders: Vec<UntranslatedShader>,
    pub non_warmable_shader_count: usize,
    pub refused_psos: Vec<RefusedPso>,
    pub driver_errors: Vec<String>,
    pub shader_hashes_to_warm: Vec<String>,
    pub headline: String,
    pub findings: Vec<String>,
    pub recommendation: String,
}

pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\x1b' && chars.peek() == Some(&'[') {
            chars.next();
            while let Some(next) = chars.next() {
                if next.is_ascii_alphabetic() {
                    break;
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Joins wrapped tracing continuation lines cleanly so multi-line Victory log records
/// parse reliably even when terminal/tee output wrapped at 120 columns or kept ANSI colors.
fn unfold_log_records(raw: &str) -> Vec<String> {
    let mut records = Vec::new();
    let mut current = String::new();

    for raw_line in raw.lines() {
        let stripped = strip_ansi(raw_line);
        let trimmed_end = stripped.trim_end_matches('\r');
        let clean = trimmed_end.trim_start();
        let bytes = clean.as_bytes();
        let starts_timestamp = bytes.len() > 20
            && bytes[4] == b'-'
            && bytes[7] == b'-'
            && bytes[10] == b'T'
            && bytes[0..4].iter().all(u8::is_ascii_digit);
        let starts_header = starts_timestamp
            || clean.starts_with("build ")
            || clean.starts_with("mapped at ")
            || clean.starts_with("title ")
            || clean.starts_with("bound ")
            || clean.starts_with("console ");

        if starts_header {
            if !current.is_empty() {
                records.push(std::mem::take(&mut current));
            }
            current.push_str(clean);
        } else if !current.is_empty() {
            let needs_space = !current.ends_with(' ')
                && (trimmed_end.starts_with(' ')
                    || current.ends_with(',')
                    || current.ends_with(':')
                    || current.ends_with(';'));
            if needs_space {
                current.push(' ');
            }
            current.push_str(clean);
        } else if !clean.is_empty() {
            records.push(clean.to_owned());
        }
    }
    if !current.is_empty() {
        records.push(current);
    }
    records
}

fn parse_number_before<'a>(text: &'a str, marker: &str) -> Option<f64> {
    let idx = text.find(marker)?;
    let prefix = text[..idx].trim_end();
    let token = prefix
        .rsplit(|c: char| c.is_whitespace() || c == '(' || c == ',' || c == ';')
        .next()?;
    token.parse::<f64>().ok()
}

fn parse_u64_after(text: &str, key: &str) -> Option<u64> {
    let idx = text.find(key)?;
    let rest = text[idx + key.len()..].trim_start();
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse::<u64>().ok()
}

fn extract_tag_value(text: &str, key: &str) -> Option<String> {
    let needle = format!("{key}=");
    let idx = text.find(&needle)?;
    let rest = &text[idx + needle.len()..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"')?;
        Some(stripped[..end].to_owned())
    } else if let Some(stripped) = rest.strip_prefix('[') {
        let end = stripped.find(']')?;
        Some(format!("[{}]", &stripped[..end]))
    } else {
        let token: String = rest.chars().take_while(|c| !c.is_whitespace()).collect();
        Some(token)
    }
}

fn parse_breakpad_u64_param(rec: &str, name: &str) -> Option<u64> {
    if !rec.contains("BacktraceBreakpad:") {
        return None;
    }
    let key = format!("parameter `{name}`, value: `");
    let idx = rec.find(&key)?;
    let rest = &rec[idx + key.len()..];
    let end = rest.find('`')?;
    rest[..end].trim().parse::<u64>().ok()
}

fn shader_error_is_warmable(err: &str) -> bool {
    let lower = err.to_ascii_lowercase();
    !(lower.contains("no wave32 lowering") && lower.contains("wave64") && lower.contains("not supported"))
}

pub fn parse_log_str(file_name: &str, raw: &str) -> LogSummary {
    let total_lines = raw.lines().count();
    let records = unfold_log_records(raw);

    let mut summary = LogSummary {
        file_name: file_name.to_owned(),
        total_lines,
        min_fps: f64::MAX,
        gameplay_min_fps: f64::MAX,
        min_vram_budget_mb: u64::MAX,
        min_free_ram_mb: u64::MAX,
        min_commit_left_mb: u64::MAX,
        ..Default::default()
    };

    let mut heap_tex_samples = Vec::new();
    let mut snapshot_samples = Vec::new();
    let mut thin_samples = Vec::new();
    let mut seen_untranslated = BTreeSet::new();
    let mut seen_refused = BTreeSet::new();
    let mut seen_warnings = BTreeSet::new();
    let mut hash_set = BTreeSet::new();

    for rec in &records {
        if rec.contains("preparing: copies")
            && let Some(fps) = parse_number_before(rec, " fps,")
        {
            let frame_ms = parse_number_before(rec, " ms/frame").unwrap_or(0.0);
            let preparing_ms = parse_number_before(rec, " preparing:").unwrap_or(0.0);
            let copies_ms = rec
                .find("copies ")
                .and_then(|i| parse_number_before(&rec[i..], " ms"))
                .unwrap_or(0.0);
            let textures_ms = rec
                .find("textures ")
                .and_then(|i| parse_number_before(&rec[i..], " ms"))
                .unwrap_or(0.0);
            let gpu_ms = parse_number_before(rec, " on the GPU").unwrap_or(0.0);
            let copy_back_ms = rec
                .find("GPU; ")
                .and_then(|i| parse_number_before(&rec[i..], " copying back"))
                .unwrap_or(0.0);
            let draws = parse_number_before(rec, " draws/frame").unwrap_or(0.0) as u64;
            let dropped_pipeline = rec
                .find("dropped ")
                .and_then(|i| parse_number_before(&rec[i..], " without a host pipeline"))
                .unwrap_or(0.0) as u64;
            let being_made = parse_number_before(rec, " being made)").unwrap_or(0.0) as u64;
            let dropped_indirect = parse_number_before(rec, " indirect;").unwrap_or(0.0) as u64;
            let heap_buffers_ms = rec
                .find("heap buffers ")
                .and_then(|i| parse_number_before(&rec[i..], " ms;"))
                .unwrap_or(0.0);

            summary.min_fps = summary.min_fps.min(fps);
            summary.max_fps = summary.max_fps.max(fps);
            if draws >= 500 {
                summary.gameplay_min_fps = summary.gameplay_min_fps.min(fps);
                summary.gameplay_max_fps = summary.gameplay_max_fps.max(fps);
            }
            summary.max_dropped_pipeline = summary.max_dropped_pipeline.max(dropped_pipeline);
            summary.max_dropped_indirect = summary.max_dropped_indirect.max(dropped_indirect);

            summary.samples.push(FrameSample {
                fps,
                frame_ms,
                preparing_ms,
                copies_ms,
                textures_ms,
                gpu_ms,
                copy_back_ms,
                draws,
                dropped_pipeline,
                being_made,
                dropped_indirect,
                heap_buffers_ms,
            });
        }

        if rec.contains("pass over textures picked by index")
            && let Some(ms) = parse_number_before(rec, " ms in its")
        {
            heap_tex_samples.push(ms);
        }

        if rec.contains("shader-written ranges:")
            && let Some(idx) = rec.find("snapshots ")
            && let Some(ms) = parse_number_before(&rec[idx..], " ms")
        {
            snapshot_samples.push(ms);
        }

        if rec.contains("VICTORY_CARD_BUFFERS_MIN_MB=1")
            && let Some(mb) = parse_number_before(rec, " MB in copies of 1 MiB or more")
        {
            summary.card_cpu_snapshot_mb = summary.card_cpu_snapshot_mb.max(mb);
        }

        if rec.contains("card buffer limits") {
            if let Some(kb) = parse_u64_after(rec, "card_buffers_min_kb=") {
                summary.card_buffers_min_kb = Some(kb);
            }
            if let Some(mb) = parse_u64_after(rec, "card_buffers_max_mb=") {
                summary.card_buffers_max_mb = Some(mb);
            }
        }

        if rec.contains("list calls translated")
            && let Some(ms) = parse_number_before(rec, " ms")
        {
            thin_samples.push(ms);
        }

        if let Some(idx) = rec.find("host copies in the card's memory:")
            && let Some(mb) =
                parse_number_before(&rec[idx + "host copies in the card's memory:".len()..], " MB")
        {
            summary.peak_card_copies_mb = summary.peak_card_copies_mb.max(mb as u64);
        }

        if rec.contains("although the card has no room for new ones") {
            summary.texture_oom_warnings += 1;
        }

        if rec.contains("ms waiting for the card in them")
            && let Some(ms) = parse_number_before(rec, " ms waiting for the card in them")
        {
            summary.card_wait_ms = summary.card_wait_ms.max(ms);
        }

        if rec.contains("card's own:") {
            if let Some(budget) = parse_number_before(rec, " MB, in use") {
                summary.min_vram_budget_mb = summary.min_vram_budget_mb.min(budget as u64);
            }
            if let Some(idx) = rec.find("the card's own:")
                && let Some(used) = parse_u64_after(&rec[idx..], "in use ")
            {
                summary.peak_vram_used_mb = summary.peak_vram_used_mb.max(used);
            }
            if let Some(idx) = rec.find("shared with the card:")
                && let Some(shared) = parse_u64_after(&rec[idx..], "in use ")
            {
                summary.peak_shared_mb = summary.peak_shared_mb.max(shared);
            }
        } else if rec.contains("memory of textures:") {
            if let Some(budget) = parse_number_before(rec, " MB, ") {
                summary.min_vram_budget_mb = summary.min_vram_budget_mb.min(budget as u64);
            }
            if let Some(idx) = rec.find("the card:")
                && let Some(used) = parse_u64_after(&rec[idx..], " ")
            {
                summary.peak_vram_used_mb = summary.peak_vram_used_mb.max(used);
            }
            if let Some(shared) = parse_number_before(rec, " MB of the PC's memory shared") {
                summary.peak_shared_mb = summary.peak_shared_mb.max(shared as u64);
            }
        }

        if rec.contains("the PC has ") && rec.contains(" left to commit") {
            if let Some(free) = parse_u64_after(rec, "the PC has ") {
                summary.min_free_ram_mb = summary.min_free_ram_mb.min(free);
            }
            if let Some(commit) = parse_number_before(rec, " MB left to commit") {
                summary.min_commit_left_mb = summary.min_commit_left_mb.min(commit as u64);
            }
        }

        if rec.contains("host memory pressure") {
            if let Some(free) = parse_u64_after(rec, "physical_free_mib=") {
                summary.min_free_ram_mb = summary.min_free_ram_mb.min(free);
            }
            if let Some(commit) = parse_u64_after(rec, "available_commit_mib=") {
                summary.min_commit_left_mb = summary.min_commit_left_mb.min(commit);
            }
        }

        if let Some(pct) = parse_breakpad_u64_param(rec, "memory.load_percent") {
            summary.peak_ram_load_percent =
                Some(summary.peak_ram_load_percent.map_or(pct, |cur| cur.max(pct)));
        }
        if let Some(free_kb) = parse_breakpad_u64_param(rec, "system.memory.free") {
            summary.min_free_ram_mb = summary.min_free_ram_mb.min(free_kb / 1024);
        }
        if let Some(swap_kb) = parse_breakpad_u64_param(rec, "system.memory.swap.free") {
            summary.min_commit_left_mb = summary.min_commit_left_mb.min(swap_kb / 1024);
        }

        if let Some(idx) = rec.find("WER - Saving ") {
            summary.crash_detected = true;
            let rest = &rec[idx + "WER - Saving ".len()..];
            if let Some(end) = rest.find(" - ") {
                let crash_file = rest[..end].trim();
                if !crash_file.is_empty() {
                    summary.crash_log_path = Some(crash_file.to_owned());
                }
            }
        }
        if rec.contains("upload_file_minidump")
            && let Some(start) = rec.find('(')
            && let Some(end) = rec[start + 1..].find(')')
        {
            summary.crash_detected = true;
            let dmp = rec[start + 1..start + 1 + end].trim();
            if !dmp.is_empty() {
                summary.crash_dump_path = Some(dmp.to_owned());
            }
        }
        if rec.contains("BacktraceBreakpad:") {
            summary.crash_detected = true;
        }

        if rec.contains("FFX FSR4 ACO: DeserializeComputePipelineStateX FAILED")
            && seen_warnings.insert("fsr4_aco_fallback".to_owned())
        {
            summary.engine_warnings.push(
                "FFX FSR4 ACO fallo al deserializar PSO (hr=0x80004001) y cayo a NewBE.".into(),
            );
        }

        if rec.contains("title pipelines to start early")
            && let Some(p) = parse_u64_after(rec, "pipelines=")
        {
            summary.early_pipelines_total = Some(p);
        }
        if rec.contains("started_early=")
            && let Some(n) = parse_u64_after(rec, "started_early=")
        {
            summary.early_pipelines_started_max = summary.early_pipelines_started_max.max(n);
        }

        if rec.contains("shader does not translate") {
            let stage = extract_tag_value(rec, "stage").unwrap_or_default();
            let hash = extract_tag_value(rec, "hash").unwrap_or_default();
            let err = rec
                .find("error=")
                .map(|i| rec[i + 6..].trim().to_owned())
                .unwrap_or_default();
            let warmable = shader_error_is_warmable(&err);
            if !hash.is_empty() && seen_untranslated.insert(hash.clone()) {
                if warmable {
                    hash_set.insert(hash.clone());
                } else {
                    summary.non_warmable_shader_count += 1;
                }
                summary.untranslated_shaders.push(UntranslatedShader {
                    stage,
                    hash,
                    error: err,
                    warmable,
                });
            }
        }

        if rec.contains("host pipeline refused") || rec.contains("host mesh pipeline refused") {
            let shaders = extract_tag_value(rec, "shaders").unwrap_or_default();
            let error = rec
                .find("error=")
                .and_then(|i| {
                    let rest = &rec[i + 6..];
                    rest.find(" shaders=").map(|j| rest[..j].trim().to_owned())
                })
                .unwrap_or_default();
            let details = rec
                .find("details=")
                .map(|i| {
                    let rest = &rec[i + 8..];
                    rest.find(" state=").map_or(rest.trim(), |j| rest[..j].trim()).to_owned()
                })
                .unwrap_or_default();
            let key = format!("{shaders}|{details}");
            if !shaders.is_empty() && seen_refused.insert(key) {
                for tok in shaders.split(|c: char| !c.is_ascii_hexdigit()) {
                    if tok.len() == 16 {
                        hash_set.insert(tok.to_owned());
                    }
                }
                summary.refused_psos.push(RefusedPso {
                    shaders,
                    error,
                    details,
                });
            }
        }

        if rec.contains("device removed") || rec.contains("DXGI_ERROR") {
            summary.driver_errors.push(rec.chars().take(240).collect());
        }
    }

    if !summary.samples.is_empty() {
        let n = summary.samples.len() as f64;
        summary.avg_fps = summary.samples.iter().map(|s| s.fps).sum::<f64>() / n;
        summary.avg_frame_ms = summary.samples.iter().map(|s| s.frame_ms).sum::<f64>() / n;
        summary.avg_copies_ms = summary.samples.iter().map(|s| s.copies_ms).sum::<f64>() / n;
        summary.avg_heap_buffers_ms = summary.samples.iter().map(|s| s.heap_buffers_ms).sum::<f64>() / n;
        summary.avg_gpu_ms = summary.samples.iter().map(|s| s.gpu_ms).sum::<f64>() / n;
        summary.avg_copy_back_ms = summary.samples.iter().map(|s| s.copy_back_ms).sum::<f64>() / n;

        let gameplay: Vec<&FrameSample> = summary.samples.iter().filter(|s| s.draws >= 500).collect();
        summary.gameplay_samples_count = gameplay.len();
        if !gameplay.is_empty() {
            summary.gameplay_avg_fps = gameplay.iter().map(|s| s.fps).sum::<f64>() / (gameplay.len() as f64);
        } else {
            summary.gameplay_min_fps = 0.0;
        }
    } else {
        summary.min_fps = 0.0;
        summary.gameplay_min_fps = 0.0;
    }
    if !heap_tex_samples.is_empty() {
        summary.avg_heap_textures_ms = heap_tex_samples.iter().sum::<f64>() / heap_tex_samples.len() as f64;
    }
    if !snapshot_samples.is_empty() {
        summary.untracked_snapshots_ms = snapshot_samples.iter().sum::<f64>() / snapshot_samples.len() as f64;
    }
    if !thin_samples.is_empty() {
        summary.avg_thin_ms = thin_samples.iter().sum::<f64>() / thin_samples.len() as f64;
    }
    if summary.min_vram_budget_mb == u64::MAX {
        summary.min_vram_budget_mb = 0;
    }
    if summary.min_free_ram_mb == u64::MAX {
        summary.min_free_ram_mb = 0;
    }
    if summary.min_commit_left_mb == u64::MAX {
        summary.min_commit_left_mb = 0;
    }
    if summary.crash_detected {
        summary.crash_reason = Some(match summary.peak_ram_load_percent {
            Some(pct) if pct >= 88 => format!(
                "Cierre inesperado del titulo con RAM al {pct}% (min {} MB libres).",
                summary.min_free_ram_mb
            ),
            _ => "Cierre inesperado / volcado BacktraceBreakpad registrado al final del log.".into(),
        });
    }
    summary.shader_hashes_to_warm = hash_set.into_iter().collect();
    populate_verdict(&mut summary);
    summary
}

fn populate_verdict(s: &mut LogSummary) {
    let mut findings = Vec::new();

    if s.crash_detected {
        findings.push(
            s.crash_reason
                .clone()
                .unwrap_or_else(|| "Crash detectado durante la sesion.".into()),
        );
    }
    if !s.driver_errors.is_empty() {
        findings.push(format!(
            "Se registraron {} errores del controlador grafico (device removed / DXGI).",
            s.driver_errors.len()
        ));
    }
    if s.avg_copy_back_ms >= 60.0 {
        findings.push(format!(
            "Copy-back alto ({:.1} ms/frame): la CPU esta leyendo demasiado desde memoria de tarjeta.",
            s.avg_copy_back_ms
        ));
    }
    if s.card_wait_ms >= 300.0 {
        findings.push(format!(
            "Bloqueos sincronicos esperando a la GPU de hasta {:.0} ms/frame (copy-back y lecturas sincronizadas).",
            s.card_wait_ms
        ));
    }
    if s.card_cpu_snapshot_mb >= 16.0 {
        findings.push(format!(
            "Hasta {:.1} MB/frame en copias grandes comparadas por CPU (el registro sugiere VICTORY_CARD_BUFFERS_MIN_MB=1).",
            s.card_cpu_snapshot_mb
        ));
    } else if let Some(min_kb) = s.card_buffers_min_kb
        && min_kb >= 4096
    {
        findings.push(format!(
            "Umbral de copia en GPU alto ({} MB minimo); muchos buffers medianos se quedan en RAM/CPU.",
            min_kb / 1024
        ));
    }
    if let (Some(min_kb), Some(max_mb)) = (s.card_buffers_min_kb, s.card_buffers_max_mb)
        && min_kb < 1024
        && s.peak_card_copies_mb > max_mb
    {
        findings.push(format!(
            "Cache GPU de copias desbordada ({} MB usados > limite {} MB con MIN_KB={min_kb}): expulsa buffers grandes a CPU.",
            s.peak_card_copies_mb, max_mb
        ));
    }
    if s.min_vram_budget_mb > 0 && s.peak_vram_used_mb.saturating_mul(100) >= s.min_vram_budget_mb.saturating_mul(94) {
        let tex_note = if s.texture_oom_warnings > 0 {
            format!(" ({} avisos sin espacio para texturas)", s.texture_oom_warnings)
        } else {
            String::new()
        };
        findings.push(format!(
            "VRAM al limite ({}/{} MB, Shared {} MB){tex_note}.",
            s.peak_vram_used_mb, s.min_vram_budget_mb, s.peak_shared_mb
        ));
    }
    if s.avg_thin_ms >= 300.0 {
        findings.push(format!(
            "Cuello CPU traduciendo llamadas de lista (VICTORY_THIN: {:.0} ms totales entre hilos/frame).",
            s.avg_thin_ms
        ));
    }
    if s.avg_heap_buffers_ms >= 80.0 || s.avg_heap_textures_ms >= 40.0 {
        findings.push(format!(
            "Presion en heaps D3D12 (buffers {:.1} ms, texturas {:.1} ms).",
            s.avg_heap_buffers_ms, s.avg_heap_textures_ms
        ));
    }
    if s.max_dropped_pipeline > 0 {
        findings.push(format!(
            "Se descartaron hasta {} draws por frame esperando pipelines sin precompilar.",
            s.max_dropped_pipeline
        ));
    }
    if s.early_pipelines_total == Some(0) && s.max_dropped_pipeline > 100 {
        findings.push("No habia pipelines tempranos precargados (early=0).".into());
    }
    if s.min_free_ram_mb > 0 && s.min_free_ram_mb < 2500 {
        let pct_note = s
            .peak_ram_load_percent
            .map_or(String::new(), |p| format!(" (pico carga {p}%)"));
        findings.push(format!(
            "RAM del sistema muy justa durante la sesion (minimo {} MB libres{}).",
            s.min_free_ram_mb, pct_note
        ));
    }
    if !s.untranslated_shaders.is_empty() || !s.refused_psos.is_empty() {
        let wave_note = if s.non_warmable_shader_count > 0 {
            format!(" ({} por wave64->wave32 no soportado)", s.non_warmable_shader_count)
        } else {
            String::new()
        };
        findings.push(format!(
            "{} shaders sin traducir{} y {} PSOs rechazados por el driver.",
            s.untranslated_shaders.len(),
            wave_note,
            s.refused_psos.len()
        ));
    }

    let effective_fps = if s.gameplay_samples_count >= 3 {
        s.gameplay_avg_fps
    } else {
        s.avg_fps
    };

    s.headline = if !s.driver_errors.is_empty() {
        "Cuelgue o reinicio del driver grafico detectado".into()
    } else if s.crash_detected {
        "Cierre inesperado del juego detectado (ver Crash Log)".into()
    } else if !s.samples.is_empty() && effective_fps < 10.0 {
        format!("Rendimiento bajo ({:.1} FPS medios en juego)", effective_fps)
    } else if !s.samples.is_empty() && effective_fps >= 24.0 && findings.is_empty() {
        format!("Ejecucion fluida ({:.1} FPS medios)", effective_fps)
    } else if s.samples.is_empty() && findings.is_empty() {
        "Registro completado sin metricas de frames".into()
    } else {
        format!("Sesion analizada ({:.1} FPS medios)", effective_fps)
    };

    if s.crash_detected && (s.peak_ram_load_percent.is_some_and(|p| p >= 88) || (s.min_free_ram_mb > 0 && s.min_free_ram_mb < 2000)) {
        s.suggested_fix = Some("apply_16gb_safe_preset".into());
        s.recommendation =
            "El juego se quedo sin RAM disponible. Activa el preset 'Xen · 16 GB RAM Anticolapso' o cierra apps pesadas antes de entrar.".into();
    } else if s.card_cpu_snapshot_mb >= 16.0 || (s.avg_copy_back_ms >= 60.0 && s.card_wait_ms >= 300.0) {
        s.suggested_fix = Some("apply_coolfox_preset".into());
        s.recommendation =
            "Activa el preset cool_fox (VICTORY_CARD_BUFFERS_MIN_MB=1 + VICTORY_RELAY=2) y precompila pipelines si existen.".into();
    } else if !s.shader_hashes_to_warm.is_empty() {
        s.suggested_fix = Some("warm_shaders".into());
        s.recommendation =
            "Guarda los hashes extraidos y precalientalos en Shaders antes de volver a entrar.".into();
    } else if s.max_dropped_pipeline > 100 {
        s.suggested_fix = Some("warm_pipelines".into());
        s.recommendation =
            "Precalienta shaders o pipelines en la pestana Shaders para evitar descartes al dibujar.".into();
    } else if s.non_warmable_shader_count > 0 {
        s.recommendation =
            "Los shaders fallidos requieren soporte wave64->wave32 en el traductor (precalentarlos no los corregira).".into();
    } else if s.min_free_ram_mb > 0 && s.min_free_ram_mb < 2500 {
        s.recommendation =
            "Si usas un equipo de 16 GB RAM, prueba el preset '16 GB RAM Anticolapso' en Versiones.".into();
    } else {
        s.recommendation = "No se aprecian cuellos criticos automaticos en este registro.".into();
    }

    s.findings = findings;
}

fn decode_log_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) && bytes.len() >= 2 {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) && bytes.len() >= 2 {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return String::from_utf16_lossy(&u16s);
    }
    let slice = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    String::from_utf8_lossy(slice).into_owned()
}

pub fn parse_log_file(path: &Path) -> Result<LogSummary, String> {
    let bytes = fs::read(path).map_err(|e| format!("Error leyendo {}: {e}", path.display()))?;
    let raw = decode_log_bytes(&bytes);
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or("run.log");
    Ok(parse_log_str(name, &raw))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_folded_frame_memory_and_refused_pso_records() {
        let sample = "\
2026-11-26T02:43:17.423Z INFO victory_gpu::pipeline::library: title pipelines to start early pipelines=1833
2026-11-26T02:44:50.938Z WARN victory_gpu::pipeline::host: host pipeline refused error=El parametro no es correcto. (0x80070057) shaders=[compute 02384a60fda6f2d0] details=root_params=1 static_samplers=0; compute(dxil=6836,ud=1,samp=0,wave=64..64,threads=128x1x1)
2026-11-26T02:45:25.067Z WARN victory_gpu::pipeline: shader does not translate; its pipelines' draws are dropped stage=\"compute\" hash=f133e35efed2a48a error=converter shader.dxil v1: unsupported
2026-11-26T02:48:36.963Z INFO victory_gpu::host: 1.6 fps, 608.1 ms/frame (269.3 preparing: copies 74.6 ms 142.4 MB, textures 6.4 ms 10.6 MB; 234.1 on the GPU; 136.8 copying back 66.9 MB), 5072 draws/frame, dropped 739 without a host pipeline (390 being made) and 367 indirect; heap buffers 1.0 passes 191.6 ms;
2026-11-26T02:48:36.990Z INFO victory_gpu::host: video memory as the system counts it, with the memory line: the card's own: budget 6372 MB, in use 5745 MB, 3762 MB could still be reserved, 0 MB reserved; the PC's shared with the card: budget 7491 MB, in use 5143 MB
2026-11-26T02:48:36.993Z INFO victory_gpu::copystat: memory: 19756 MB private (5446 MB of it in memory; the PC has 2472 MB free and 5411 MB left to commit);
";
        let s = parse_log_str("test.log", sample);
        assert_eq!(s.early_pipelines_total, Some(1833));
        assert_eq!(s.refused_psos.len(), 1);
        assert_eq!(s.untranslated_shaders.len(), 1);
        assert_eq!(s.samples.len(), 1);
        assert!((s.avg_fps - 1.6).abs() < 0.01);
        assert_eq!(s.peak_vram_used_mb, 5745);
        assert_eq!(s.min_vram_budget_mb, 6372);
        assert_eq!(s.peak_shared_mb, 5143);
        assert_eq!(s.min_free_ram_mb, 2472);
        assert_eq!(s.min_commit_left_mb, 5411);
        assert_eq!(s.shader_hashes_to_warm.len(), 2);
    }

    #[test]
    fn detects_cool_fox_cpu_snapshots_and_card_waits() {
        let sample = "\
2026-11-26T18:51:49.836Z INFO victory_gpu::host: 0.2 fps, 4009.0 ms/frame (283.3 preparing: copies 68.4 ms 135.0 MB, textures 49.8 ms 203.2 MB; 3689.2 on the GPU; 1866.5 copying back 38.7 MB), 2588 draws/frame, dropped 2975 without a host pipeline (356 being made) and 1524 indirect; heap buffers 1.0 passes 10.2 ms;
2026-11-26T18:51:49.836Z INFO victory_gpu::host: submissions sent ahead per frame: 54.0 in 14.0 settles (0.0 flights each time), 3689.2 ms waiting for the card in them;
2026-11-26T18:51:49.836Z INFO victory_gpu::shadow: shader writes looked for on the CPU per frame: 252.6 MB in 429 ranges of title buffers' copies (221.4 MB snapshotted), of them 221.4 MB in copies of 1 MiB or more (VICTORY_CARD_BUFFERS_MIN_MB=1 would have the card look there)
";
        let s = parse_log_str("coolfox-native.log", sample);
        assert!((s.card_cpu_snapshot_mb - 221.4).abs() < 0.01);
        assert!((s.card_wait_ms - 3689.2).abs() < 0.01);
        assert_eq!(s.suggested_fix.as_deref(), Some("apply_coolfox_preset"));
    }

    #[test]
    fn parses_residency_oom_breakpad_crash_and_wave64_classification() {
        let sample = "\
2026-11-26T22:13:43.749130Z  WARN victory_gpu::residency: host memory pressure: physical_free_mib=2875 available_commit_mib=5619
2026-11-26T22:14:00.000Z INFO victory_gpu::shadow: vram_budget_mb=6372 card_buffers_min_kb=16384 card_buffers_max_mb=512 card buffer limits
2026-11-26T22:15:13.690737Z  WARN victory_gpu::pipeline: shader does not translate; stage=\"compute\" hash=6b82bc7d22016cb5 error=converter shader.dxil v1: GFX10 code at 0x0: no wave32 lowering for this wave64 program is not supported
2026-11-26T22:16:00.000Z INFO victory_gpu::host: 30.0 fps, 33.3 ms/frame (1.0 preparing: copies 0.0 ms 0.0 MB, textures 0.0 ms 0.0 MB; 5.0 on the GPU; 0.0 copying back 0.0 MB), 40 draws/frame, dropped 0 without a host pipeline (0 being made) and 0 indirect; heap buffers 1.0 passes 0.0 ms;
2026-11-26T22:19:53.000Z INFO victory_gpu::host: 2.5 fps, 400.0 ms/frame (250.0 preparing: copies 60.0 ms 120.0 MB, textures 10.0 ms 20.0 MB; 120.0 on the GPU; 40.0 copying back 20.0 MB), 5100 draws/frame, dropped 800 without a host pipeline (10 being made) and 20 indirect; heap buffers 1.0 passes 85.0 ms;
2026-11-26T22:20:13.729909Z  INFO title: WER - Saving t:\\victory-20261126-232013-29216.crash.log - 2590 bytes
2026-11-26T22:20:16.521805Z  INFO title: BacktraceBreakpad:file:488:parameter `memory.load_percent`, value: `93`
2026-11-26T22:20:16.521820Z  INFO title: BacktraceBreakpad:file:488:parameter `system.memory.free`, value: `1149072`
";
        let s = parse_log_str("oom.log", sample);
        assert!(s.crash_detected);
        assert_eq!(s.crash_log_path.as_deref(), Some("t:\\victory-20261126-232013-29216.crash.log"));
        assert_eq!(s.peak_ram_load_percent, Some(93));
        assert_eq!(s.min_free_ram_mb, 1122);
        assert_eq!(s.non_warmable_shader_count, 1);
        assert!(s.shader_hashes_to_warm.is_empty());
        assert_eq!(s.gameplay_samples_count, 1);
        assert!((s.gameplay_avg_fps - 2.5).abs() < 0.01);
        assert_eq!(s.card_buffers_min_kb, Some(16384));
        assert_eq!(s.suggested_fix.as_deref(), Some("apply_16gb_safe_preset"));
    }

    #[test]
    fn parses_thin_vram_saturation_and_card_buffer_overflow() {
        let sample = "\
2026-11-26T23:31:00.000Z INFO victory_gpu::shadow: vram_budget_mb=6778 card_buffers_min_kb=64 card_buffers_max_mb=640 card buffer limits
2026-11-26T23:31:05.000Z INFO victory_gpu::host: 2.6 fps, 384.0 ms/frame (120.0 preparing: copies 30.0 ms 90.0 MB, textures 15.0 ms 40.0 MB; 21.5 on the GPU; 38.2 copying back 12.0 MB), 4416 draws/frame, dropped 624 without a host pipeline (4 being made) and 1365 indirect; heap buffers 1.0 passes 23.1 ms;
2026-11-26T23:31:05.001Z INFO victory_gpu::host: video memory as the system counts it, with the memory line: the card's own: budget 6778 MB, in use 6754 MB, 0 MB could still be reserved, 0 MB reserved; the PC's shared with the card: budget 8120 MB, in use 6276 MB
2026-11-26T23:31:05.002Z INFO victory_gpu::shadow: host copies in the card's memory: 3251 copies 720 MB, their bytes from before 720 MB; per frame: 3251.0
2026-11-26T23:31:05.003Z INFO victory_gpu::list::thin: list calls translated by threads of ours per frame (VICTORY_THIN): 12904 in 1205.5 ms (all threads), 12.0 lists, 18.0 pieces; left in the middle 0.00
2026-11-26T23:31:05.004Z INFO victory_gpu::resource: the texture's pool in the card was told to grow by 128 MB, although the card has no room for new ones
";
        let s = parse_log_str("thin-overflow.log", sample);
        assert!((s.avg_thin_ms - 1205.5).abs() < 0.01);
        assert_eq!(s.peak_card_copies_mb, 720);
        assert_eq!(s.texture_oom_warnings, 1);
        assert_eq!(s.card_buffers_min_kb, Some(64));
        assert_eq!(s.card_buffers_max_mb, Some(640));
        assert!(s.findings.iter().any(|f| f.contains("desbordada")));
        assert!(s.findings.iter().any(|f| f.contains("VRAM al limite")));
        assert!(s.findings.iter().any(|f| f.contains("VICTORY_THIN")));
    }
}
