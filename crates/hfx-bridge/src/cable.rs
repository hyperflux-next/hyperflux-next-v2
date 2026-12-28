// SPDX-License-Identifier: GPL-2.0-only

//! The same settings (`settings.rs`) for a device on its cable or its own
//! dongle, where there's no receiver and OpenRazer's driver talks to the
//! device itself. The driver takes whatever answer it finds, and has no lock
//! for other programs. With both asking at once, a third of its reads came
//! back wrong on the tested mouse. So openrazer-daemon is stopped for each
//! exchange, a few milliseconds, and goes on right after it.

use crate::hidraw::{self, HidFeature, HidrawControl};
use crate::settings::{Next, Talk};
use crate::transport::{Control, Exchanged, Failure, NotSent, Timing};
use hfx_proto::devices;
use hfx_proto::errors::{ErrorCode, rpc_error, rpc_error_with};
use hfx_proto::ids::HumanMessage;
use hfx_proto::messages::{Extras, Lane, RpcError, SettingValues};
use hfx_proto::report::{self, Report};
use rustix::fs::Access;
use rustix::io::Errno;
use rustix::process::{Pid, Signal, getuid, kill_process};
use serde::Serialize;
use std::io::{self, Read};
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

/// The argument that makes the program a [`OpenRazer::guard`].
pub const GUARD: &str = "--continue";
/// As the kernel cuts it off.
const DAEMON: &str = "openrazer-daemo";
/// The driver sleeps for up to 400 ms inside an exchange, and stops after it.
const STOPS_WITHIN: Duration = Duration::from_secs(1);
const TIMING: Timing = Timing {
    timeout_ms: 200,
    first_get_delay_us: 4_000,
    get_interval_us: 0,
    reread_busy: true,
    stale: None,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Connection {
    Cable,
    Dongle,
}

/// A device as the computer sees it without the receiver: its product id
/// there and in our table, and the interface and transaction id OpenRazer's
/// driver uses for it.
struct Way(u16, u16, Connection, u8, u8);

const WAYS: [Way; 4] = [
    Way(0x00cc, 0x00cd, Connection::Cable, 0, 0x1f),
    Way(0x00cd, 0x00cd, Connection::Dongle, 0, 0x1f),
    Way(0x0298, 0x0296, Connection::Cable, 3, 0x1f),
    Way(0x0296, 0x0296, Connection::Dongle, 2, 0x9f),
];

#[derive(Debug, Serialize)]
pub struct Device {
    pub product_id: u16,
    pub name: &'static str,
    pub connection: Connection,
    /// Whether this user may open it.
    pub access: bool,
    pub extras: Extras,
    #[serde(skip)]
    node: String,
    #[serde(skip)]
    id: u8,
}

/// The devices there are now. Buttons, macros and profiles have no commands
/// here, so an app gets a no for the first two.
///
/// # Errors
/// Fails when sysfs can't be read.
pub fn devices() -> io::Result<Vec<Device>> {
    let mut out = Vec::new();
    for Way(product_id, ours, connection, interface, id) in WAYS {
        let Some(entry) = devices::device(ours) else {
            continue;
        };
        let Some(extras) = entry.extras() else {
            continue;
        };
        let found = match hidraw::usb_devices(product_id) {
            // Without a hidraw device there's no directory either.
            Err(e) if e.kind() == io::ErrorKind::NotFound => Vec::new(),
            found => found?,
        };
        for found in found {
            let Some(node) = found.nodes.get(&interface) else {
                continue;
            };
            let access = rustix::fs::access(node.as_str(), Access::READ_OK | Access::WRITE_OK);
            out.push(Device {
                product_id,
                name: entry.name,
                connection,
                access: access.is_ok(),
                extras: Extras {
                    buttons: false,
                    macros: false,
                    ..extras.clone()
                },
                node: node.clone(),
                id,
            });
        }
    }
    Ok(out)
}

/// Reads the settings of the device with this product id, after writing the
/// ones in `set`.
///
/// # Errors
/// What an app gets in place of the settings.
pub fn settings(
    product_id: u16,
    profile: Option<u8>,
    set: SettingValues,
) -> Result<SettingValues, RpcError> {
    let own = |e: io::Error| rpc_error_with(ErrorCode::NothingSent, Some(&format!("({e})")));
    let mut found = devices().map_err(own)?.into_iter();
    let device = found
        .find(|d| d.product_id == product_id)
        .ok_or_else(|| said(ErrorCode::NothingSent, "The device isn't plugged in."))?;
    let talk = Talk::new(device.extras, profile, set).map_err(rpc_error)?;
    let feature = hidraw::open_feature(&device.node).map_err(|e| match e {
        Errno::ACCESS | Errno::PERM => said(
            ErrorCode::NothingSent,
            "Your user may not open this device. OpenRazer's group allows it.",
        ),
        e => own(e.into()),
    })?;
    let program = std::env::current_exe().map_err(own)?;
    // One of these at a time: a second one could let the daemon go on
    // halfway through an exchange of the first.
    let lock = std::fs::File::open(&program).map_err(own)?;
    lock.lock().map_err(own)?;
    let openrazer = OpenRazer::guard(&program, daemons()).map_err(own)?;
    run(feature, device.id, talk, &openrazer).map_err(|code| match code {
        ErrorCode::NothingSent => said(
            code,
            "The device didn't answer, so nothing was changed. It may be asleep.",
        ),
        code => rpc_error(code),
    })
}

fn said(code: ErrorCode, text: &str) -> RpcError {
    let message = HumanMessage::new(text).expect("short enough");
    RpcError {
        code: code.text(),
        message,
    }
}

/// # Errors
/// See [`Talk::result`].
pub fn run(
    feature: Box<dyn HidFeature>,
    id: u8,
    mut talk: Talk,
    openrazer: &OpenRazer,
) -> Result<SettingValues, ErrorCode> {
    let mut control = HidrawControl(feature);
    loop {
        match talk.step() {
            Next::Done => break,
            Next::Wait(ms) => std::thread::sleep(Duration::from_millis(ms)),
            Next::Send(mut request) => {
                request[report::TRANSACTION_ID] = id;
                if !talk.answered(exchange(&mut control, &request, openrazer)) {
                    break;
                }
            }
        }
    }
    talk.result()
}

fn exchange(
    control: &mut HidrawControl,
    request: &Report,
    openrazer: &OpenRazer,
) -> Result<Report, Failure> {
    let Some(_paused) = openrazer.pause() else {
        return Err(Failure::NotSent(NotSent::Deadline));
    };
    // There are no lanes here.
    let Exchanged { result, .. } = control.exchange(Lane::Pointer, request, TIMING);
    result
}

/// This user's openrazer-daemon. There's one, unless somebody started more.
fn daemons() -> Vec<Pid> {
    let Ok(all) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    all.flatten()
        .filter(|e| {
            let comm = std::fs::read_to_string(e.path().join("comm"));
            comm.is_ok_and(|c| c.trim_end() == DAEMON)
                && e.metadata().is_ok_and(|m| m.uid() == getuid().as_raw())
        })
        .filter_map(|e| Pid::from_raw(e.file_name().to_str()?.parse().ok()?))
        .collect()
}

/// openrazer-daemon, and a second process that lets it go on should this
/// one die while it's stopped.
pub struct OpenRazer {
    daemons: Vec<Pid>,
    guard: Option<Child>,
}

impl OpenRazer {
    /// # Errors
    /// The second process didn't start. Nothing is stopped without it.
    pub fn guard(program: &Path, daemons: Vec<Pid>) -> io::Result<Self> {
        let start = || {
            Command::new(program)
                .arg(GUARD)
                .args(daemons.iter().map(|p| p.as_raw_nonzero().to_string()))
                .stdin(Stdio::piped())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                // Ctrl+C in a terminal goes to the whole group.
                .process_group(0)
                .spawn()
        };
        let guard = (!daemons.is_empty()).then(start).transpose()?;
        Ok(Self { daemons, guard })
    }

    /// None when it doesn't stop in time.
    pub fn pause(&self) -> Option<Paused<'_>> {
        let paused = Paused(&self.daemons);
        let end = Instant::now() + STOPS_WITHIN;
        for pid in &self.daemons {
            let _ = kill_process(*pid, Signal::STOP);
        }
        while !self.daemons.iter().all(|p| stopped(*p)) {
            if Instant::now() > end {
                return None;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        Some(paused)
    }
}

impl Drop for OpenRazer {
    fn drop(&mut self) {
        if let Some(guard) = &mut self.guard {
            drop(guard.stdin.take());
            let _ = guard.wait();
        }
    }
}

/// The daemon goes on when this is dropped.
pub struct Paused<'a>(&'a [Pid]);

impl Drop for Paused<'_> {
    fn drop(&mut self) {
        go_on(self.0);
    }
}

fn go_on(daemons: &[Pid]) {
    for pid in daemons {
        let _ = kill_process(*pid, Signal::CONT);
    }
}

/// Whether every thread has stopped. One inside the driver does so when its
/// exchange is over.
fn stopped(pid: Pid) -> bool {
    let tasks = format!("/proc/{}/task", pid.as_raw_nonzero());
    let Ok(tasks) = std::fs::read_dir(tasks) else {
        return true; // it's gone
    };
    tasks.flatten().all(|t| {
        let stat = std::fs::read_to_string(t.path().join("stat")).unwrap_or_default();
        let state = stat.rsplit_once(") ").map(|(_, rest)| rest.chars().next());
        state.is_none_or(|s| matches!(s, Some('T' | 't' | 'Z' | 'X')))
    })
}

/// The second process: waits until the first one closes the pipe or dies.
pub fn stand_guard(daemons: impl Iterator<Item = String>) {
    let daemons: Vec<Pid> = daemons
        .filter_map(|p| Pid::from_raw(p.parse().ok()?))
        .collect();
    let _ = io::stdin().read_to_end(&mut Vec::new());
    go_on(&daemons);
}
