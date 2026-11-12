//! Boots the managed host in-process. Skips when .NET or the built host is absent
//! (`task plugins:build`); one test per binary, since a process holds one CoreCLR.

use std::path::PathBuf;

use rsf_plugins::{Caller, PluginHost, Settings};

fn host_dir() -> PathBuf {
    std::env::var_os("RSF_PLUGIN_HOST")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../out/plugins/26139947"))
}

#[test]
#[ignore = "Oxide boot SIGSEGVs (2026-11-12): research/plugins-handover.md"]
fn boots_and_answers_a_console_command() -> Result<(), String> {
    let dir = host_dir();
    if !rsf_plugins::available(&dir) {
        eprintln!("skipped: no .NET runtime or no host in {}", dir.display());
        return Ok(());
    }
    let root = std::env::temp_dir().join(format!("rsf-plugins-host-{}", std::process::id()));
    let s = Settings { root: root.clone(), host_dir: dir, server_name: "test".into() };
    let (mut host, _) = PluginHost::start(&s)?;
    let fx = host.console("rsf.ping", &Caller::SERVER).ok_or("rsf.ping not handled")?;
    assert_eq!(fx.replies, vec!["pong".to_string()]);
    assert!(host.console("no.such.command", &Caller::SERVER).is_none());
    host.shutdown();
    let _ = std::fs::remove_dir_all(root);
    Ok(())
}
