// SPDX-License-Identifier: GPL-2.0-only

//! `hyperfluxctl probe receiver`: the bridge's fixed read-only questions to
//! each receiver itself (`devices::RECEIVER_PROBES`) and the raw answers, to
//! see whether this receiver keeps a list of its devices the way other Razer
//! receivers do. It's a diagnostic, not an everyday command. The bridge
//! asks two of them itself, for the paired slots.
//!
//! `hyperfluxctl pair` starts or stops the receiver's own looking for
//! devices and pairing, and waits for the receiver to say how it ended.

use crate::{Context, EXIT_ATTENTION, EXIT_OK, Failure, bridge, print_json};
use hfx_proto::devices::{PAIRING_LIMIT_MS, RECEIVER_PROBES, device, pairable};
use hfx_proto::errors::ErrorCode;
use hfx_proto::messages::{DeviceKind, Pairing, PairingEnd, PairingResult, PairingStep};
use hfx_proto::negotiation::{FEATURE_PAIRING, FEATURE_PROBE_RECEIVER};
use hfx_proto::rpc::Call;
use serde_json::json;
use std::path::Path;
use std::time::Duration;

fn spaced(bytes: &[u8]) -> String {
    let hex: Vec<String> = bytes.iter().map(|b| format!("{b:02x}")).collect();
    hex.join(" ")
}

/// # Errors
/// When the bridge cannot be reached or doesn't offer the probe.
pub fn run(ctx: &mut Context<'_>, socket: Option<&Path>, json: bool) -> Result<i32, Failure> {
    let mut client = bridge::connect(socket, &[FEATURE_PROBE_RECEIVER])?;
    let snapshot = client
        .snapshot()
        .map_err(|e| bridge::failed("snapshot", &e))?;
    let mut all = Vec::new();
    for r in &snapshot.receivers {
        let probe = client.probe_receiver(r.receiver_id.clone());
        let probe = probe.map_err(|e| bridge::failed("probe", &e))?;
        all.push(json!({"receiver_id": r.receiver_id, "inventory": probe.inventory, "answers": probe.answers}));
        if json {
            continue;
        }
        writeln!(ctx.out, "{}", r.receiver_id)?;
        for ((tx, class, command, _), answer) in RECEIVER_PROBES.iter().zip(&probe.answers) {
            // Status, data size and the first 16 data bytes.
            let answer = answer.as_ref().map_or("no answer".into(), |a| {
                let a = a.bytes();
                format!("status {:02x}, size {}: {}", a[0], a[5], spaced(&a[8..24]))
            });
            writeln!(ctx.out, "  {tx:02x} {class:02x}:{command:02x}  {answer}")?;
        }
        let inventory = spaced(probe.inventory.as_slice());
        writeln!(ctx.out, "  inventory  {inventory}")?;
    }
    if json {
        print_json(ctx.out, &json!({ "receivers": all }))?;
    }
    Ok(EXIT_OK)
}

/// The device a look found: 37 02, how many, then the first one's id.
fn found(event: &[u8]) -> Option<String> {
    let [_, 0x37, 2, 1..=u8::MAX, high, low, ..] = *event else {
        return None;
    };
    let pid = u16::from_be_bytes([high, low]);
    let name = device(pid).map_or("a device HyperFlux Next V2 doesn't know", |d| d.name);
    Some(if pairable(pid) {
        format!("Found {name}. Pair it with: hyperfluxctl pair {pid:04x}")
    } else {
        format!("Found {name} ({pid:04x}), which hyperfluxctl can't pair yet")
    })
}

/// # Errors
/// When the bridge cannot be reached, doesn't offer pairing, has no
/// receiver or can't start the step.
pub fn pair(
    ctx: &mut Context<'_>,
    socket: Option<&Path>,
    json: bool,
    (step, product_id, kind): (PairingStep, Option<u16>, Option<DeviceKind>),
) -> Result<i32, Failure> {
    let mut client = bridge::connect(socket, &[FEATURE_PAIRING])?;
    let snapshot = client
        .snapshot()
        .map_err(|e| bridge::failed("snapshot", &e))?;
    let Some(receiver) = snapshot.receivers.first().map(|r| r.receiver_id.clone()) else {
        return Err(Failure::new("no receiver is connected"));
    };
    let waits = matches!(step, PairingStep::Look | PairingStep::Pair);
    if !json && waits {
        let s = PAIRING_LIMIT_MS / 1000;
        writeln!(
            ctx.out,
            "{receiver}: waiting for the receiver, {s} s at most. Ctrl+C stops."
        )?;
    }
    let params = Pairing {
        receiver_id: receiver.clone(),
        step,
        product_id,
        kind,
    };
    // Past the bridge's own limit, after which it answers.
    let wait = Duration::from_millis(PAIRING_LIMIT_MS + 5_000);
    let result: PairingResult = client.call(Call::Pairing(params), wait).map_err(|e| {
        let mut failure = bridge::failed("pairing", &e);
        if let Some(code) = e.code().and_then(ErrorCode::from_id) {
            failure.message += &format!("\nDo: {}", code.entry().action);
        }
        failure
    })?;
    let code = result.code.as_ref();
    let code = code.and_then(|c| ErrorCode::from_id(c.as_str()));
    if json {
        print_json(ctx.out, &result)?;
    } else {
        let answer = result.answer.as_ref().map(|a| a.bytes()[0]);
        let answer = answer.map_or("no answer".into(), |s| format!("status {s:02x}"));
        let end = match (result.end, step) {
            (PairingEnd::Done, PairingStep::Pair) => "paired",
            (PairingEnd::Done, PairingStep::Unpair) => "unpaired",
            (PairingEnd::Done, _) => "looking ended",
            (PairingEnd::TimedOut, _) => "timed out",
            (PairingEnd::Stopped, _) => "stopped",
            (PairingEnd::Refused, _) => "the receiver didn't take it",
        };
        writeln!(ctx.out, "{receiver}: {end} ({answer})")?;
        for event in &result.events {
            writeln!(ctx.out, "  {}", spaced(event.as_slice()))?;
        }
        for found in result.events.iter().filter_map(|e| found(e.as_slice())) {
            writeln!(ctx.out, "{found}")?;
        }
        if let Some(entry) = code.map(ErrorCode::entry) {
            writeln!(
                ctx.out,
                "[{}] {}\nDo: {}",
                entry.id, entry.summary, entry.action
            )?;
        }
    }
    let fine = result.end == PairingEnd::Done && code.is_none() || step == PairingStep::Stop;
    Ok(if fine { EXIT_OK } else { EXIT_ATTENTION })
}
