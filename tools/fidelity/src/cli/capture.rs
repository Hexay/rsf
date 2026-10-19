//! `windows`, `grab` and `capture` (window capture driven by the director's signal file).

use super::Args;

#[cfg(not(windows))]
pub fn windows(_: &Args) -> Result<u8, String> {
    Err("window capture is Windows-only".into())
}

#[cfg(not(windows))]
pub fn grab(_: &Args) -> Result<u8, String> {
    Err("window capture is Windows-only".into())
}

#[cfg(not(windows))]
pub fn capture(_: &Args) -> Result<u8, String> {
    Err("window capture is Windows-only".into())
}

#[cfg(windows)]
pub use win::{capture, grab, windows};

#[cfg(windows)]
mod win {
    use super::Args;
    use fidelity::capture::{Method, capture_window, list_windows, use_physical_pixels};
    use fidelity::clientcfg;
    use fidelity::meta::{self, FrameMeta};
    use fidelity::scenes::SceneFile;
    use fidelity::signal::{Event, SignalTail};
    use std::path::Path;
    use std::time::{Duration, Instant};

    /// Signal file polling period; well inside any scene's hold window.
    const POLL: Duration = Duration::from_millis(50);

    pub fn windows(a: &Args) -> Result<u8, String> {
        a.only(&[])?;
        use_physical_pixels();
        for w in list_windows().iter().filter(|w| !w.title.is_empty()) {
            println!(
                "{:?}\t{}{}",
                w.title,
                w.class,
                if w.minimized { "\t(minimized)" } else { "" }
            );
        }
        Ok(0)
    }

    fn method(a: &Args) -> Result<Method, String> {
        a.or("method", "printwindow").parse()
    }

    pub fn grab(a: &Args) -> Result<u8, String> {
        a.only(&["title", "class", "method"])?;
        use_physical_pixels();
        let out = Path::new(a.pos(0, "output png")?);
        let title = a.get("title").ok_or("--title is required")?;
        let img = capture_window(title, a.get("class"), method(a)?)?;
        img.save(out)
            .map_err(|e| format!("{}: {e}", out.display()))?;
        println!("{}x{} -> {}", img.width(), img.height(), out.display());
        Ok(0)
    }

    /// The real client's vertical FOV: `--fov`, else `graphics.fov` from its client.cfg.
    fn client_fov(a: &Args) -> Result<(Option<f32>, String), String> {
        if let Some(v) = a.get("fov") {
            let v = v.parse().map_err(|_| format!("--fov: not a number: {v}"))?;
            return Ok((Some(v), "--fov".into()));
        }
        let cfg = clientcfg::load(Path::new(a.or("cfg", clientcfg::DEFAULT_CFG)));
        let fov = cfg
            .ok()
            .and_then(|c| c.get("graphics.fov").and_then(|v| v.parse().ok()));
        Ok((
            fov,
            if fov.is_some() {
                "client.cfg"
            } else {
                "unknown"
            }
            .into(),
        ))
    }

    /// Tails the run's signal file; on each `capture` saves `<run>/<as>/<scene>.png`, on `done`
    /// exits. Starts at the file's end: start this before the director's first scene.
    pub fn capture(a: &Args) -> Result<u8, String> {
        a.only(&["run", "as", "title", "class", "method", "fov", "cfg"])?;
        use_physical_pixels();
        let f = SceneFile::load(Path::new(a.pos(0, "scenes file")?))?;
        let (fov_v, fov_source) = client_fov(a)?;
        println!("client FOV {fov_v:?} ({fov_source})");
        let dir =
            Path::new(a.get("run").ok_or("--run <dir> is required")?).join(a.or("as", "vanilla"));
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let (title, class, m) = (
            a.or("title", "Rust"),
            a.get("class").or(Some("UnityWndClass")),
            method(a)?,
        );
        let mut tail = SignalTail::from_end(&f.run.signal_file);
        println!(
            "waiting for signals in {} (window {title:?}, {m:?}) -> {}",
            f.run.signal_file.display(),
            dir.display()
        );
        let mut missed = 0u32;
        loop {
            for s in tail.poll() {
                match s.event {
                    Event::Start => println!("run {} started", s.run),
                    Event::Scene => println!("{}: settling", s.scene),
                    Event::Capture => {
                        let t = Instant::now();
                        let path = dir.join(format!("{}.png", s.scene));
                        match capture_window(title, class, m) {
                            Ok(img) => {
                                img.save(&path)
                                    .map_err(|e| format!("{}: {e}", path.display()))?;
                                let size = (img.width(), img.height());
                                let m = FrameMeta {
                                    source: "window-capture".into(),
                                    fov_v,
                                    fov_source: fov_source.clone(),
                                    width: size.0,
                                    height: size.1,
                                    pose: None,
                                    server_poses: s.poses.clone(),
                                };
                                meta::write(&dir, &s.scene, &m).map_err(|e| e.to_string())?;
                                let warn = if size != (f.run.width, f.run.height) {
                                    format!(" (scene file wants {}x{})", f.run.width, f.run.height)
                                } else {
                                    String::new()
                                };
                                println!(
                                    "{}: {}x{} in {} ms -> {}{warn}",
                                    s.scene,
                                    size.0,
                                    size.1,
                                    t.elapsed().as_millis(),
                                    path.display()
                                );
                            }
                            Err(e) => {
                                missed += 1;
                                eprintln!("{}: capture failed: {e}", s.scene);
                            }
                        }
                    }
                    Event::Done => {
                        println!("done; {missed} captures failed");
                        return Ok(u8::from(missed > 0));
                    }
                }
            }
            std::thread::sleep(POLL);
        }
    }
}
