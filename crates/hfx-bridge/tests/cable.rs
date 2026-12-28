// SPDX-License-Identifier: GPL-2.0-only

//! Settings without the receiver. The simulator's devices stand in for the
//! ones on a cable (they answer to the same ids) and `sleep` for
//! openrazer-daemon.

use hfx_bridge::cable::{self, GUARD, OpenRazer};
use hfx_bridge::hidraw::{HidFeature, HidHost};
use hfx_bridge::settings::Talk;
use hfx_bridge::sim::{Sim, SimHidraw};
use hfx_proto::devices;
use hfx_proto::errors::ErrorCode;
use hfx_proto::messages::{Lane, SettingValues};
use rustix::io::Errno;
use rustix::process::{Pid, Signal, kill_process};
use serde_json::{Value, json};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::time::{Duration, Instant};

const PROGRAM: &str = env!("CARGO_BIN_EXE_hyperflux-next-settings");
const MOUSE: (u16, u8) = (0x00cd, 0x1f);
const KEYBOARD: (u16, u8) = (0x0296, 0x9f);

struct Devices {
    sim: Sim,
    dir: tempfile::TempDir,
}

impl Devices {
    fn new() -> Self {
        let (sim, dir) = (Sim::new(1), tempfile::tempdir().unwrap());
        let (serving, path) = (sim.clone(), dir.path().join("sim.sock"));
        std::thread::spawn(move || serving.serve(&path));
        let made = Instant::now() + Duration::from_secs(5);
        while !dir.path().join("sim.sock").exists() {
            assert!(Instant::now() < made);
            std::thread::sleep(Duration::from_millis(5));
        }
        Self { sim, dir }
    }

    fn feature(&self) -> Box<dyn HidFeature> {
        let path = self.dir.path().join("sim.sock");
        let mut host = SimHidraw::connect(&path, Arc::default()).unwrap();
        let node = host.scan().unwrap()[0].nodes[&0].clone();
        host.open_feature(&node).unwrap()
    }

    fn ask(&self, of: (u16, u8), profile: Option<u8>, set: Value) -> Result<Value, ErrorCode> {
        let nobody = OpenRazer::guard(Path::new(PROGRAM), Vec::new()).unwrap();
        ask(self.feature(), of, profile, set, &nobody)
    }
}

fn ask(
    feature: Box<dyn HidFeature>,
    (pid, id): (u16, u8),
    profile: Option<u8>,
    set: Value,
    openrazer: &OpenRazer,
) -> Result<Value, ErrorCode> {
    let set: SettingValues = serde_json::from_value(set).unwrap();
    let extras = devices::device(pid).unwrap().extras().unwrap();
    let talk = Talk::new(extras, profile, set)?;
    cable::run(feature, id, talk, openrazer).map(|v| json!(v))
}

#[test]
fn reads_and_writes() {
    let d = Devices::new();
    let set = json!({
        "reel-speed": "high",
        "charge-limit": { "on": true, "percent": 65 },
        "tracking": { "lift_off": 20, "landing": 10 },
    });
    let now = d.ask(MOUSE, Some(2), set.clone()).unwrap();
    for (name, value) in set.as_object().unwrap() {
        assert_eq!(&now[name], value);
    }
    assert_eq!(now.as_object().unwrap().len(), 5, "{now}");
    // Only profile 2 has the new speed.
    let first = d.ask(MOUSE, Some(1), json!({})).unwrap();
    assert_ne!(first["reel-speed"], "high");
    let set = json!({ "idle-dimming": { "on": true, "minutes": 7 } });
    let now = d.ask(KEYBOARD, None, set.clone()).unwrap();
    assert_eq!(now["idle-dimming"], set["idle-dimming"]);
}

#[test]
fn says_what_went_wrong() {
    let d = Devices::new();
    let far = json!({ "charge-limit": { "on": true, "percent": 101 } });
    assert_eq!(d.ask(MOUSE, None, far), Err(ErrorCode::InvalidRequest));
    let other = json!({ "reel-speed": "low" });
    assert_eq!(
        d.ask(KEYBOARD, None, other.clone()),
        Err(ErrorCode::NotControllable)
    );
    d.sim.set_asleep(0, Lane::Pointer, true);
    assert_eq!(d.ask(MOUSE, Some(1), other), Err(ErrorCode::NothingSent));
    d.sim.set_asleep(0, Lane::Pointer, false);
    // The write gets an answer, and none of the reads after it a value.
    let reads = [
        (0x02, 0xa3),
        (0x02, 0xa2),
        (0x07, 0x93),
        (0x07, 0x92),
        (0x0b, 0x8b),
    ];
    d.sim.set_unsupported(0, Lane::Pointer, &reads);
    let gone = d.ask(MOUSE, Some(1), json!({ "acceleration": "low" }));
    assert_eq!(gone, Err(ErrorCode::MayHaveBeenSent));
}

/// A process with openrazer-daemon's name.
struct Daemon(Child);

impl Daemon {
    fn new() -> Self {
        Self(Command::new("sleep").arg("60").spawn().unwrap())
    }

    fn pid(&self) -> Pid {
        Pid::from_child(&self.0)
    }

    fn state(&self) -> char {
        state(self.0.id())
    }

    fn goes_on(&self) -> bool {
        let end = Instant::now() + Duration::from_secs(5);
        while self.state() == 'T' && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(1));
        }
        self.state() != 'T'
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn state(pid: u32) -> char {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    let rest = stat.rsplit_once(") ").unwrap().1;
    rest.chars().next().unwrap()
}

/// Notes the daemon's state at every transfer.
struct Watched(Box<dyn HidFeature>, u32, Arc<std::sync::Mutex<String>>);

impl HidFeature for Watched {
    fn set(&mut self, report: &[u8]) -> Result<(), Errno> {
        self.2.lock().unwrap().push(state(self.1));
        self.0.set(report)
    }

    fn get(&mut self, buffer: &mut [u8]) -> Result<usize, Errno> {
        self.2.lock().unwrap().push(state(self.1));
        self.0.get(buffer)
    }
}

#[test]
fn openrazer_waits_for_each_exchange() {
    let (d, daemon, seen) = (Devices::new(), Daemon::new(), Arc::default());
    let openrazer = OpenRazer::guard(Path::new(PROGRAM), vec![daemon.pid()]).unwrap();
    let watched = Watched(d.feature(), daemon.0.id(), Arc::clone(&seen));
    let set = json!({ "acceleration": "medium" });
    let now = ask(Box::new(watched), MOUSE, None, set, &openrazer).unwrap();
    assert_eq!(now["acceleration"], "medium");
    let seen = seen.lock().unwrap();
    assert!(seen.len() >= 16 && seen.chars().all(|s| s == 'T'), "{seen}");
    assert!(daemon.goes_on());
}

#[test]
fn openrazer_goes_on_when_the_program_dies() {
    let daemon = Daemon::new();
    let mut guard = Command::new(PROGRAM)
        .args([GUARD, &daemon.0.id().to_string()])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    kill_process(daemon.pid(), Signal::STOP).unwrap();
    std::thread::sleep(Duration::from_millis(100));
    assert_eq!(daemon.state(), 'T');
    drop(guard.stdin.take());
    assert!(guard.wait().unwrap().success());
    assert!(daemon.goes_on());
}

#[test]
fn the_program_prints_json() {
    let said = |args: &[&str]| {
        let out = Command::new(PROGRAM).args(args).output().unwrap();
        let value: Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
        (out.status.code().unwrap(), value)
    };
    let (code, list) = said(&[]);
    assert!(code == 0 && list["devices"].is_array(), "{list}");
    let (code, value) = said(&["ffff"]);
    assert_eq!((code, &value["error"]["code"]), (1, &json!("HFX-109")));
    let (code, value) = said(&["00cc", "--set", r#"{"reel-speed":"lowish"}"#]);
    assert_eq!((code, &value["error"]["code"]), (1, &json!("HFX-103")));
    for wrong in [&["mouse"][..], &["00cc", "--set"], &["00cc", "low", "1"]] {
        assert_eq!(said(wrong), (2, Value::Null));
    }
}
