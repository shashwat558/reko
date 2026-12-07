//! Linux: a hum-free copy of the microphone, made by PipeWire.
//!
//! Laptop mics pick up mains hum (50/60 Hz and harmonics), loudest on the
//! charger. On Windows and macOS the recorder filters it out with Web Audio,
//! but WebKitGTK can't record camera video together with a Web Audio track (the
//! video comes out empty). So on Linux the filtering happens in PipeWire: a
//! filter-chain, run as its own small `pipewire` process, offers a virtual
//! microphone ("Reko microphone (hum removed)") fed from the default mic.
//! WebKit pins its capture to the device it opened and won't let it be moved,
//! and only sees devices that existed when it first listed them, so the filter
//! starts before the recorder window loads and the page opens it by id.

use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const NODE: &str = "reko_clean_mic";
pub const LABEL: &str = "Reko microphone (hum removed)";

static RUNNING: Mutex<Option<Child>> = Mutex::new(None);

/// A steep low cut under the voice range plus narrow notches on the hum
/// frequencies, the same filter the other platforms use.
fn config() -> String {
    let mut nodes = vec![
        r#"{ type = builtin name = hp1 label = bq_highpass control = { "Freq" = 75 "Q" = 0.54 } }"#.to_string(),
        r#"{ type = builtin name = hp2 label = bq_highpass control = { "Freq" = 75 "Q" = 1.31 } }"#.to_string(),
    ];
    let mut names = vec!["hp1".to_string(), "hp2".to_string()];
    for hz in [50, 60, 100, 120, 150, 180] {
        let q = if hz < 70 { 8 } else { 25 };
        nodes.push(format!(r#"{{ type = builtin name = n{hz} label = bq_notch control = {{ "Freq" = {hz} "Q" = {q} }} }}"#));
        names.push(format!("n{hz}"));
    }
    let links: Vec<String> = names
        .windows(2)
        .map(|w| format!(r#"{{ output = "{}:Out" input = "{}:In" }}"#, w[0], w[1]))
        .collect();
    format!(
        r#"context.properties = {{ log.level = 0 }}
context.spa-libs = {{ audio.convert.* = audioconvert/libspa-audioconvert support.* = support/libspa-support }}
context.modules = [
  {{ name = libpipewire-module-rt flags = [ ifexists nofail ] }}
  {{ name = libpipewire-module-protocol-native }}
  {{ name = libpipewire-module-client-node }}
  {{ name = libpipewire-module-adapter }}
  {{ name = libpipewire-module-filter-chain
    args = {{
      node.description = "{LABEL}"
      media.name = "{LABEL}"
      filter.graph = {{
        nodes = [ {nodes} ]
        links = [ {links} ]
      }}
      audio.channels = 1
      audio.position = [ MONO ]
      capture.props = {{ node.name = "{NODE}_in" node.passive = true }}
      playback.props = {{ node.name = "{NODE}" media.class = Audio/Source }}
    }}
  }}
]
"#,
        nodes = nodes.join("\n          "),
        links = links.join("\n          "),
    )
}

/// Is the virtual microphone visible to apps (through PipeWire's Pulse layer)?
fn visible() -> bool {
    Command::new("pactl")
        .args(["list", "short", "sources"])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).lines().any(|l| l.split_whitespace().nth(1) == Some(NODE)))
        .unwrap_or(false)
}

/// Start the virtual microphone (if it isn't running) and wait until apps can
/// see it. Returns its label, which the recorder looks for among the devices.
pub fn start() -> Result<&'static str> {
    let mut running = RUNNING.lock();
    if let Some(child) = running.as_mut() {
        if child.try_wait().ok().flatten().is_none() {
            return Ok(LABEL);
        }
        *running = None;
    }
    let dir = std::env::temp_dir().join(format!("reko-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let conf = dir.join("clean-mic.conf");
    std::fs::write(&conf, config())?;
    let mut cmd = Command::new("pipewire");
    cmd.arg("-c").arg(&conf).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    // End with Reko, even if Reko is killed rather than quit.
    unsafe {
        cmd.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    let mut child = cmd.spawn().context("PipeWire isn't available")?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while !visible() {
        if child.try_wait().ok().flatten().is_some() || Instant::now() > deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(anyhow!("PipeWire couldn't start the hum filter"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    log::info!("hum-free microphone started");
    *running = Some(child);
    Ok(LABEL)
}

pub fn stop() {
    if let Some(mut child) = RUNNING.lock().take() {
        let _ = child.kill();
        let _ = child.wait();
        log::info!("hum-free microphone stopped");
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn config_chains_every_filter() {
        let c = super::config();
        assert!(c.contains(r#"output = "hp1:Out" input = "hp2:In""#));
        assert!(c.contains(r#"output = "n150:Out" input = "n180:In""#));
        assert_eq!(c.matches("label = bq_notch").count(), 6);
    }
}
