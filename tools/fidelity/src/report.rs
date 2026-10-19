//! `report.json`, `report.md` and `index.html` for a compared run, in its report directory.

use crate::allow::Allow;
use crate::run::{RunDirs, SceneResult, Status};
use std::fmt::Write as _;

fn status_word(s: Status) -> &'static str {
    match s {
        Status::Pass => "PASS",
        Status::Allowed => "ALLOWED",
        Status::Fail => "FAIL",
        Status::Missing => "MISSING",
    }
}

/// One row of numbers, shared by the markdown and HTML tables. Frames that show different views
/// get no numbers: they would read as small, plausible errors.
fn cells(r: &SceneResult) -> Vec<String> {
    let comparable = r
        .misses
        .iter()
        .all(|m| !matches!(m.failure.metric, "pose" | "view_match"));
    let Some(m) = r.metrics.as_ref().filter(|_| comparable) else {
        let mut row = vec!["-".to_string(); 9];
        row[0] = "views differ".into();
        return row;
    };
    vec![
        format!("{:.2}", m.de_mean),
        format!("{:.2}", m.de_p95),
        format!("{:.3}", m.ssim),
        format!("{:.3}", m.ssim_ms),
        format!("{:.3}", m.edge_f1),
        format!("{:+.1},{:+.1}", m.shift[0], m.shift[1]),
        format!("{:.4}", m.scale),
        format!("{:.1}", m.parallax_px),
        format!("{:+.2}", m.exposure_ev),
    ]
}

const HEADERS: [&str; 9] = [
    "ΔE mean",
    "ΔE p95",
    "SSIM",
    "SSIM ms",
    "edge F1",
    "shift px",
    "scale",
    "parallax px",
    "exposure EV",
];

fn misses_text(r: &SceneResult) -> String {
    r.misses
        .iter()
        .map(|m| {
            let f = &m.failure;
            match &m.allowed {
                Some(why) => format!(
                    "{} {:.3} vs {:.3} (allowed: {why})",
                    f.metric, f.value, f.limit
                ),
                None => format!("{} {:.3} vs {:.3}", f.metric, f.value, f.limit),
            }
        })
        .collect::<Vec<_>>()
        .join("; ")
}

pub fn markdown(title: &str, results: &[SceneResult], unused: &[Allow]) -> String {
    let mut s = format!(
        "# Fidelity: {title}\n\n| scene | status | {} |\n|---|---|",
        HEADERS.join(" | ")
    );
    s.push_str(&"---|".repeat(HEADERS.len()));
    s.push('\n');
    for r in results {
        let _ = writeln!(
            s,
            "| {} | {} | {} |",
            r.name,
            status_word(r.status),
            cells(r).join(" | ")
        );
    }
    s.push('\n');
    for r in results.iter().filter(|r| r.status != Status::Pass) {
        let _ = writeln!(s, "- **{}**: {}", r.name, misses_text(r));
        for c in &r.causes {
            let _ = writeln!(s, "  - likely: {c}");
        }
        if !r.note.is_empty() {
            let _ = writeln!(s, "  - note: {}", r.note);
        }
    }
    for a in unused {
        let _ = writeln!(
            s,
            "- unused allow entry: {} / {} ({})",
            a.scene, a.metric, a.reason
        );
    }
    s
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn html(title: &str, dirs: &RunDirs, results: &[SceneResult]) -> String {
    let mut s = String::from(
        "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width'>\
         <style>:root{color-scheme:light dark}body{font:14px system-ui;margin:16px}\
         table{border-collapse:collapse}td,th{padding:3px 8px;border-bottom:1px solid #8884}\
         .FAIL,.MISSING{color:#d33}.PASS{color:#2a2}.ALLOWED{color:#c80}\
         .imgs{display:flex;flex-wrap:wrap;gap:6px}.imgs figure{margin:0}\
         .imgs img{width:320px;max-width:100%}figcaption{font-size:12px}</style>",
    );
    let _ = write!(
        s,
        "<title>Fidelity {0}</title><h1>Fidelity: {0}</h1><table><tr><th>scene<th>status",
        esc(title)
    );
    for h in HEADERS {
        let _ = write!(s, "<th>{h}");
    }
    for r in results {
        let st = status_word(r.status);
        let _ = write!(
            s,
            "<tr><td><a href='#{0}'>{0}</a><td class={st}>{st}",
            esc(&r.name)
        );
        for c in cells(r) {
            let _ = write!(s, "<td>{c}");
        }
    }
    s.push_str("</table>");
    for r in results {
        let st = status_word(r.status);
        let _ = write!(
            s,
            "<h2 id='{0}'>{0} <span class={st}>{st}</span></h2>",
            esc(&r.name)
        );
        if !r.misses.is_empty() {
            let _ = write!(s, "<p>{}</p>", esc(&misses_text(r)));
        }
        for c in &r.causes {
            let _ = write!(s, "<p>likely: {}</p>", esc(c));
        }
        if !r.note.is_empty() {
            let _ = write!(s, "<p>note: {}</p>", esc(&r.note));
        }
        s.push_str("<div class=imgs>");
        let n = &r.name;
        for (src, cap) in [
            (
                format!("../{}/{n}.png", dirs.reference),
                dirs.reference.to_string(),
            ),
            (format!("../{}/{n}.png", dirs.ours), dirs.ours.to_string()),
            (format!("{n}.de.png"), "ΔE00 (white = 30+)".into()),
            (format!("{n}.ssim.png"), "1 − SSIM".into()),
            (
                format!("{n}.edges.png"),
                "edges: red ref, green ours, yellow both".into(),
            ),
        ] {
            let _ = write!(
                s,
                "<figure><img src='{}' loading=lazy><figcaption>{}</figcaption></figure>",
                esc(&src),
                esc(&cap)
            );
        }
        s.push_str("</div>");
    }
    s
}

/// Writes the three report files into the run directory.
pub fn write_reports(
    dirs: &RunDirs,
    title: &str,
    results: &[SceneResult],
    unused: &[Allow],
) -> Result<(), String> {
    let json = serde_json::to_string_pretty(results).map_err(|e| e.to_string())?;
    for (name, body) in [
        ("report.json", json),
        ("report.md", markdown(title, results, unused)),
        ("index.html", html(title, dirs, results)),
    ] {
        let p = dirs.out().join(name);
        std::fs::write(&p, body).map_err(|e| format!("{}: {e}", p.display()))?;
    }
    Ok(())
}
