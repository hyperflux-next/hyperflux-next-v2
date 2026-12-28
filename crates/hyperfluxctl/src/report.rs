// SPDX-License-Identifier: GPL-2.0-only

//! `hyperfluxctl report`: one file the owner of a device we haven't tested
//! can make and attach to a device-support request. It gathers `devices`,
//! a guided capture, `bench --defaults`, what each button or key does,
//! `doctor`, `probe receiver` and the bridge's own journal lines for this
//! boot, masked the way the support bundle is.

use crate::args::Bench;
use crate::{
    Context, EXIT_OK, Failure, bridge, bundle, commands, create_private, lines, probe, utc,
};
use hfx_proto::client::Client;
use hfx_proto::ids::{EventLimit, Sequence, WaitTimeoutMs};
use hfx_proto::messages::{BenchQuery, Capture, DeviceKind, Lane, Snapshot};
use hfx_proto::negotiation::FEATURE_CAPTURE;
use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant, SystemTime};

pub const DEFAULT_SECONDS: u32 = 180;
const BENCH_ITERATIONS: u16 = 200;
/// Journal lines worth keeping: the OpenRazer side, refused commands, serial
/// reads and the cable twin.
const JOURNAL_KEYWORDS: [&str; 5] = ["openrazer", "refused", "serial", "cable", "keeper"];

/// The bridge builds the queries, and `--defaults` measures each device at
/// the wait it uses for it.
fn bench_defaults() -> Bench {
    Bench {
        device: None,
        delays_us: Vec::new(),
        retries_us: Vec::new(),
        iterations: BENCH_ITERATIONS,
        query: BenchQuery::Firmware,
        reread_busy: false,
        defaults: true,
    }
}

/// Runs a command that writes one JSON document and gives back what it
/// wrote. When the command fails, the section holds the reason, and
/// `left_out` gets it too: the rest of the report is still worth having.
fn section(
    ctx: &mut Context<'_>,
    left_out: &mut Vec<String>,
    name: &str,
    run: impl FnOnce(&mut Context<'_>) -> Result<i32, Failure>,
) -> Value {
    let mut out = Vec::new();
    let result = run(&mut Context {
        out: &mut out,
        system: ctx.system,
        prompt: ctx.prompt,
    });
    let read =
        result.and_then(|_| serde_json::from_slice(&out).map_err(|e| Failure::new(e.to_string())));
    read.unwrap_or_else(|failure| {
        left_out.push(format!("{name} ({})", failure.message));
        json!({"error": failure.message})
    })
}

/// The guided capture's steps: what to ask the owner to do, and whether
/// it is only worth doing with a mouse.
const PHASES: [(&str, bool); 5] = [
    ("Leave the device alone.", false),
    ("Use it: move the mouse and press some keys.", false),
    ("Lift the mouse off its mat, then put it back.", true),
    ("Unplug the device's cable, then plug it in again.", false),
    ("Let the device sleep, then wake it.", false),
];

/// Whether to ask for the mat: a mouse is there, or something unknown on
/// the pointer's lane, or nothing has been named yet.
fn maybe_mouse(snapshot: &Snapshot) -> bool {
    let mut devices = lines::devices(snapshot).map(|(_, d)| d).peekable();
    devices.peek().is_none()
        || devices.any(|d| match d.kind {
            DeviceKind::Unknown => d.lane == Lane::Pointer,
            kind => kind == DeviceKind::Mouse,
        })
}

/// Tells the owner something: on stderr with `--json`, where stdout is for
/// the document. Nobody reading it is no reason to stop.
fn say(ctx: &mut Context<'_>, json: bool, text: &str) {
    if json {
        eprintln!("{text}");
    } else {
        let _ = writeln!(ctx.out, "{text}").and_then(|()| ctx.out.flush());
    }
}

/// Prompts the owner through the phases while collecting the bridge's
/// capture events. If the bridge goes away, what came until then stays, with
/// the reason.
fn guided_capture(
    ctx: &mut Context<'_>,
    client: &mut Client,
    phases: &[&str],
    (json, seconds): (bool, u32),
    stop: &AtomicBool,
) -> (Value, Option<String>) {
    let each = Duration::from_secs(u64::from(seconds)) / u32::try_from(phases.len()).unwrap_or(1);
    let max_events = EventLimit::new(256).expect("in range");
    let mut events: Vec<Value> = Vec::new();
    let mut after: Option<Sequence> = None;
    let mut gaps = 0;
    let mut error = None;
    'phases: for (n, step) in phases.iter().enumerate() {
        let (secs, steps) = (each.as_secs(), phases.len());
        say(ctx, json, &format!("[{}/{steps}] {step} ({secs}s)", n + 1));
        let until = Instant::now() + each;
        while Instant::now() < until {
            if stop.load(Ordering::Relaxed) {
                break 'phases;
            }
            let left = until.saturating_duration_since(Instant::now());
            let slice = u32::try_from(left.as_millis()).map_or(1000, |ms| ms.clamp(1, 1000));
            let result = client.capture(Capture {
                after,
                max_events,
                timeout_ms: WaitTimeoutMs::new(slice).expect("in range"),
            });
            let result = match result {
                Ok(result) => result,
                Err(e) => {
                    error = Some(bridge::failed("capture", &e).message);
                    break 'phases;
                }
            };
            gaps += usize::from(result.gap && after.is_some());
            events.extend(result.events.iter().map(|e| json!(e)));
            after = Some(result.next);
        }
    }
    let guide = json!({"seconds": seconds, "events": events.len(), "gaps": gaps, "error": error});
    (json!({"guide": guide, "events": events}), error)
}

/// `journalctl` for the bridge and the keeper this boot, kept to the lines
/// that matter. Both log when they start, so an empty answer means this
/// login can't read the system's journal: journalctl calls that a success.
fn journal(ctx: &Context<'_>) -> Value {
    let line = "journalctl -b -q -o cat --no-pager -u hyperflux-next-bridge.service \
                -u hyperflux-next-keeper.service";
    let out = ctx.system.run_any(line, Duration::from_secs(5));
    let text = out
        .filter(|o| o.success)
        .map_or(String::new(), |o| o.stdout);
    let matters = |line: &&str| {
        let lower = line.to_ascii_lowercase();
        JOURNAL_KEYWORDS.iter().any(|k| lower.contains(k))
    };
    let kept: Vec<&str> = text.lines().filter(matters).collect();
    json!({"readable": !text.is_empty(), "lines": kept})
}

/// # Errors
/// When the bridge cannot be reached, the file exists or cannot be written.
pub fn run(
    ctx: &mut Context<'_>,
    socket: Option<&Path>,
    json_only: bool,
    seconds: u32,
    output: Option<&Path>,
    stop: &AtomicBool,
) -> Result<i32, Failure> {
    let mut client = bridge::connect(socket, &[FEATURE_CAPTURE])?;
    let first = client
        .snapshot()
        .map_err(|e| bridge::failed("snapshot", &e))?;
    let (stamp, created) = utc(SystemTime::now());
    let default = || PathBuf::from(format!("hyperflux-next-report-{stamp}.json"));
    let path = output.map_or_else(default, Path::to_path_buf);
    // Reserve the name now, 0600, so a long capture can't be overwritten
    // meanwhile and the owner learns of a clash before doing the capture.
    let mut file = create_private(&path)?;
    let intro = format!(
        "Making a device report in {}. It takes about {seconds} seconds; \
         do what each step asks. Ctrl-C stops early.",
        path.display()
    );
    say(ctx, json_only, &intro);
    let phases: Vec<&str> = PHASES
        .iter()
        .filter(|(_, mouse_only)| !mouse_only || maybe_mouse(&first))
        .map(|(step, _)| *step)
        .collect();
    let mode = (json_only, seconds);
    let (capture, cut) = guided_capture(ctx, &mut client, &phases, mode, stop);
    let mut left_out: Vec<String> = cut
        .map(|why| format!("part of the capture ({why})"))
        .into_iter()
        .collect();
    say(
        ctx,
        json_only,
        "Keep the device awake for a few more seconds.",
    );
    let bench = section(ctx, &mut left_out, "bench", |c| {
        crate::bench::run(c, socket, true, &bench_defaults())
    });
    let assignments = match crate::assignments::read(socket) {
        Ok((found, busy)) => {
            left_out.extend(busy);
            found
        }
        Err(failure) => {
            left_out.push(format!("buttons and keys ({})", failure.message));
            json!({"error": failure.message})
        }
    };
    let probe = section(ctx, &mut left_out, "probe receiver", |c| {
        probe::run(c, socket, true)
    });
    let (facts, assessment) = commands::assess(ctx, socket);
    let devices = commands::devices_json(facts.snapshot().unwrap_or(&first));
    let doctor = bundle::shared_doctor(ctx.system, &facts, assessment);
    let journal = journal(ctx);
    if journal["readable"] == false {
        left_out.push("the services' log (this login can't read the system journal)".into());
    }

    let mut report = json!({
        "report": "hyperflux-next-report",
        "version": hfx_proto::PRODUCT_VERSION,
        "created": created,
        "host": {"kernel": ctx.system.read("/proc/sys/kernel/osrelease")},
        "devices": devices,
        "capture": capture,
        "bench": bench,
        "assignments": assignments,
        "doctor": doctor,
        "probe_receiver": probe,
        "journal": journal,
    });
    bundle::mask(&mut report, &mut Vec::new());
    bundle::hide_socket(&mut report, socket);

    let bytes = serde_json::to_vec_pretty(&report).expect("a JSON value serializes");
    if let Err(e) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
        // Half a report helps nobody, and its name would be taken.
        let _ = std::fs::remove_file(&path);
        return Err(Failure::new(format!(
            "writing {} failed: {e}",
            path.display()
        )));
    }
    if json_only {
        let done = json!({"output": path, "left_out": left_out});
        crate::print_json(ctx.out, &done)?;
        return Ok(EXIT_OK);
    }
    for what in &left_out {
        writeln!(ctx.out, "Not in the report: {what}.")?;
    }
    if !left_out.is_empty() {
        writeln!(ctx.out, "The rest is there, and it's still worth sending.")?;
    }
    writeln!(ctx.out, "Report written: {}", path.display())?;
    Ok(EXIT_OK)
}
