// SPDX-License-Identifier: GPL-2.0-only

//! The report's buttons and keys: what each one does now, as the device
//! itself says. A mouse lists its buttons (02/84), then answers for each
//! one (02/8c). A keyboard lists its keys with what they do, nine to a page
//! (02/8f). Only these reads go out, for slot 0 (what the device does now)
//! on the normal layer and on Hypershift.

use crate::bench::{self, Target};
use crate::{Failure, bridge};
use hfx_proto::client::Client;
use hfx_proto::ids::{ExchangeTimeoutMs, LeaseId, lower_hex};
use hfx_proto::messages::{DeviceKind, TransactOutcome};
use hfx_proto::negotiation::FEATURE_NATIVE_ROUTES;
use hfx_proto::report;
use serde_json::{Value, json};
use std::path::Path;
use std::thread;
use std::time::Duration;

/// A page of 02/8f: the slot and layer asked for, then eight bytes per key.
/// Where the page was asked to start isn't sent back.
const KEYS_PER_PAGE: usize = 9;
/// An app that draws on a device holds its lease between frames too, and
/// may never let go while it draws.
const LEASE_TRIES: u32 = 50;

struct Asking<'a> {
    client: &'a mut Client,
    lease: &'a LeaseId,
    target: &'a Target<'a>,
    answers: Vec<Value>,
}

impl Asking<'_> {
    /// Sends one read and keeps what came back. The answer's bytes are
    /// returned only when the device said ok.
    fn ask(&mut self, id: u8, size: usize, args: &[u8]) -> Result<Option<Vec<u8>>, Failure> {
        let mut padded = [0; 80];
        padded[..args.len()].copy_from_slice(args);
        let request = report::build(0x1f, 0x02, id, &padded[..size]);
        let timeout = ExchangeTimeoutMs::new(500).expect("in range");
        let result = self
            .client
            .transact(self.lease, self.target.token, &request, timeout);
        let result = result.map_err(|e| bridge::failed("transact", &e))?;
        let mut kept = json!({"ask": format!("02/{id:02x}"), "args": lower_hex(args)});
        let answer = match (result.outcome, result.response) {
            (TransactOutcome::Matched, Some(response)) => {
                let response = response.bytes();
                let data = &response[report::ARGS..report::ARGS + size];
                kept["status"] = json!(response[report::STATUS]);
                kept["data"] = json!(lower_hex(data));
                let ok = response[report::STATUS] == report::STATUS_SUCCESS;
                ok.then(|| data.to_vec())
            }
            (outcome, _) => {
                kept["outcome"] = json!(outcome);
                kept["code"] = json!(result.code);
                None
            }
        };
        self.answers.push(kept);
        Ok(answer)
    }

    fn mouse(&mut self) -> Result<(), Failure> {
        let Some(list) = self.ask(0x84, 80, &[])? else {
            return Ok(());
        };
        let count = usize::from(list[0]).min(list.len() - 1);
        for &button in list[1..=count].iter().filter(|b| **b != 0) {
            for layer in 0..=1 {
                self.ask(0x8c, 10, &[0, button, layer])?;
            }
        }
        Ok(())
    }

    fn keyboard(&mut self) -> Result<(), Failure> {
        for layer in 0..=1 {
            let mut start = 0;
            // A full page goes on after its last key. The limit is there in
            // case a keyboard ignores where to start.
            for _ in 0..32 {
                let Some(page) = self.ask(0x8f, 80, &[0, layer, start])? else {
                    break;
                };
                let keys = page[2..2 + 8 * KEYS_PER_PAGE].chunks(8).map(|k| k[0]);
                let keys: Vec<u8> = keys.filter(|k| *k != 0).collect();
                match keys.last() {
                    Some(&last) if keys.len() == KEYS_PER_PAGE && last >= start => {
                        let Some(next) = last.checked_add(1) else {
                            break;
                        };
                        start = next;
                    }
                    _ => break,
                }
            }
        }
        Ok(())
    }
}

fn lease_soon(
    client: &mut Client,
    target: &Target<'_>,
) -> Result<Result<LeaseId, String>, Failure> {
    let mut tries = LEASE_TRIES;
    loop {
        match bench::lease(client, target)? {
            Err(_) if tries > 1 => {
                tries -= 1;
                thread::sleep(Duration::from_millis(100));
            }
            got => return Ok(got),
        }
    }
}

/// What the devices said, and the ones another program kept to itself.
///
/// # Errors
/// When the bridge can't be reached or goes away meanwhile.
pub fn read(socket: Option<&Path>) -> Result<(Value, Vec<String>), Failure> {
    let mut client = bridge::connect(socket, &[FEATURE_NATIVE_ROUTES])?;
    let snapshot = client
        .snapshot()
        .map_err(|e| bridge::failed("snapshot", &e))?;
    let routes = client
        .list_routes()
        .map_err(|e| bridge::failed("list-routes", &e))?;
    // Bench says when no device can be asked, so here it's only noted.
    let targets = match bench::targets(&snapshot, &routes, None) {
        Ok((targets, _)) => targets,
        Err(why) => {
            let none = json!({"slot": 0, "devices": [], "none": why.message});
            return Ok((none, Vec::new()));
        }
    };
    let (mut devices, mut busy) = (Vec::new(), Vec::new());
    for target in &targets {
        let kind = target.route.kind;
        if !matches!(kind, DeviceKind::Mouse | DeviceKind::Keyboard) {
            continue;
        }
        let mut entry = json!({
            "device_id": target.route.device_id.to_string(),
            "name": target.name,
            "product_id": format!("{:04x}", target.route.product_id),
        });
        match lease_soon(&mut client, target)? {
            Err(holder) => {
                let what = if kind == DeviceKind::Mouse {
                    "buttons"
                } else {
                    "keys"
                };
                busy.push(format!(
                    "the {what} of {} (in use by {holder})",
                    target.name
                ));
                entry["error"] = json!(format!("in use by {holder}"));
            }
            Ok(lease) => {
                let mut asking = Asking {
                    client: &mut client,
                    lease: &lease,
                    target,
                    answers: Vec::new(),
                };
                let done = if kind == DeviceKind::Mouse {
                    asking.mouse()
                } else {
                    asking.keyboard()
                };
                entry["answers"] = json!(asking.answers);
                let _ = client.release_lease(&lease);
                done?;
            }
        }
        devices.push(entry);
    }
    Ok((json!({"slot": 0, "devices": devices}), busy))
}
