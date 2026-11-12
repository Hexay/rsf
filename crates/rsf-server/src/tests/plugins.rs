//! `+rsf.plugins`: real Oxide in the server, two top-50 uMod plugins from out/modscan/src/oxide
//! (`tools/modscan/fetch.sh`) plus one of ours for a timer, a console command and chat. The only
//! test in this binary that boots CoreCLR (one runtime per process). Skips without .NET, the built
//! host (`task plugins:build`) or the fetched plugins.

use std::path::{Path, PathBuf};
use std::time::Duration;

use rsf_net::{ConsoleCommandC2S, Payload};

use super::craft_fixture::lines;
use super::harness::Harness;

const REAL: [&str; 2] = ["NoGiveNotices", "BGrade"];

const OURS: &str = r#"
namespace Oxide.Plugins
{
    [Info("RsfTimer", "rsf", "1.0.0")]
    class RsfTimer : RustPlugin
    {
        void OnPlayerConnected(BasePlayer player) =>
            timer.Once(2f, () => player.ChatMessage("tick " + player.displayName));

        [ConsoleCommand("rsf.plugincount")]
        void Count(ConsoleSystem.Arg arg) => arg.ReplyWith(plugins.GetAll().Length.ToString());

        [ChatCommand("echo")]
        void Echo(BasePlayer player, string command, string[] args) => player.ChatMessage(string.Join(" ", args));
    }
}
"#;

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The Oxide root with the plugins, or why the test skips.
fn setup() -> Result<PathBuf, String> {
    let host = repo().join(crate::plugins::DEFAULT_PLUGIN_HOST);
    if !rsf_plugins::available(&host) {
        return Err(format!("no .NET or no host in {}", host.display()));
    }
    let src = repo().join("out/modscan/src/oxide");
    let root = std::env::temp_dir().join(format!("rsf-server-plugins-{}", std::process::id()));
    let dir = root.join("plugins");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in REAL {
        let from = src.join(format!("{name}.cs"));
        std::fs::copy(&from, dir.join(format!("{name}.cs"))).map_err(|e| format!("{}: {e}", from.display()))?;
    }
    std::fs::write(dir.join("RsfTimer.cs"), OURS).map_err(|e| e.to_string())?;
    Ok(root)
}

fn chat(h: &mut Harness, line: &str) -> Vec<String> {
    lines(&h.send(1, ConsoleCommandC2S(format!("chat.say \"{line}\"")).encode().unwrap()))
}

#[test]
fn oxide_plugins_load_and_answer_console_chat_and_timers() {
    let root = match setup() {
        Ok(r) => r,
        Err(why) => return eprintln!("skipped: {why}"),
    };
    let host = repo().join(crate::plugins::DEFAULT_PLUGIN_HOST);
    let mut h = Harness::with(|c| {
        c.plugins.dir = Some(root.clone());
        c.plugins.host = host;
    });
    h.advance(Duration::from_millis(50));
    h.join(1, 7);

    let out = crate::console::run_server(h.sim.world_mut(), "rsf.plugincount");
    // RustCore + the three of the directory.
    assert_eq!(out.as_deref(), Some("4"), "every plugin loaded (see the [plugins] log)");

    assert_eq!(chat(&mut h, "/echo a b"), [r#"chat.add "2" "0" "a b""#]);

    let mut ticks = Vec::new();
    for _ in 0..60 {
        ticks.extend(lines(&h.advance(Duration::from_millis(50))));
    }
    assert!(ticks.contains(&r#"chat.add "2" "0" "tick player7""#.to_owned()), "{ticks:?}");
    let _ = std::fs::remove_dir_all(Path::new(&root));
}
