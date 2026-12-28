// SPDX-License-Identifier: GPL-2.0-only

//! Looking for devices and pairing, on the simulated receiver. It takes
//! the commands, and the tests send its reports about them.

mod common;

use common::{Harness, token, wait_for};
use hfx_bridge::sim::Sim;
use hfx_proto::client::{Client, ClientError};
use hfx_proto::devices::{Kind, pairing_command, unpair_command};
use hfx_proto::framing::{read_frame, write_frame};
use hfx_proto::ids::LeaseDurationMs;
use hfx_proto::messages::{
    DeviceKind, Lane, LeaseOutcome, Pairing, PairingEnd, PairingResult, PairingStep, Settings,
    SettingsResult,
};
use hfx_proto::report::{self, Report};
use hfx_proto::rpc::Call;
use serde_json::json;
use std::os::unix::net::UnixStream;
use std::thread;
use std::time::Duration;

/// A client for both, once both devices are up.
fn client(h: &Harness) -> Client {
    let mut c = h.client(&["pairing", "native-routes"]);
    token(&mut c, Lane::Pointer);
    token(&mut c, Lane::Keyboard);
    c
}

type Answer = Result<PairingResult, ClientError>;

fn ask(c: &mut Client, step: PairingStep, pid: Option<u16>) -> Answer {
    call(c, step, pid, None)
}

fn look_for(c: &mut Client, kind: DeviceKind) -> Answer {
    call(c, PairingStep::Look, None, Some(kind))
}

fn call(c: &mut Client, step: PairingStep, pid: Option<u16>, kind: Option<DeviceKind>) -> Answer {
    let receiver_id = c.snapshot().unwrap().receivers[0].receiver_id.clone();
    let product_id = pid;
    let params = Pairing {
        receiver_id,
        step,
        product_id,
        kind,
    };
    c.call(Call::Pairing(params), Duration::from_secs(5))
}

/// What went to the receiver itself, the bridge's 00:bf reads left out.
fn commands(sim: &Sim) -> Vec<Report> {
    let mut sent = sim.unrouted(0);
    sent.retain(|r| r[report::COMMAND] != 0xbf);
    sent
}

/// Sends the receiver's report once the command is in.
fn answer_later(sim: &Sim, command: Report, said: &'static [u8]) -> thread::JoinHandle<()> {
    let sim = sim.clone();
    thread::spawn(move || {
        wait_for(5, || commands(&sim).contains(&command));
        sim.report(0, &[said[0], said[1], 0x01]);
        sim.report(0, said);
    })
}

#[test]
fn look_and_pair() {
    let h = Harness::start();
    let mut c = client(&h);
    // A keyboard's look goes to the keyboard's slot.
    let look = pairing_command(true, Kind::Keyboard, None);
    let sent = answer_later(&h.sim, look, &[0x09, 0x37, 0x02, 0x01, 0x02, 0x96]);
    let result = look_for(&mut c, DeviceKind::Keyboard).unwrap();
    sent.join().unwrap();
    assert_eq!((result.end, result.code), (PairingEnd::Done, None));
    assert_eq!(result.answer.unwrap().bytes()[0], report::STATUS_SUCCESS);
    let events: Vec<_> = result
        .events
        .iter()
        .map(|e| e.as_slice().to_vec())
        .collect();
    assert_eq!(events, [vec![9, 0x37, 1], vec![9, 0x37, 2, 1, 2, 0x96]]);
    // Both devices are free again.
    let keyboard = token(&mut c, Lane::Keyboard);
    let lease = common::lease(&mut c, &keyboard);
    c.release_lease(&lease).unwrap();

    let pair = pairing_command(true, Kind::Mouse, Some(0x00cd));
    let sent = answer_later(&h.sim, pair, &[0x05, 0x36, 0x03]);
    let result = ask(&mut c, PairingStep::Pair, Some(0x00cd)).unwrap();
    sent.join().unwrap();
    assert_eq!(result.end, PairingEnd::TimedOut);
    assert_eq!(result.code.unwrap().as_str(), "HFX-117");
    assert_eq!(result.events.len(), 2);

    let look = pairing_command(true, Kind::Mouse, None);
    let sent = answer_later(&h.sim, look, &[0x05, 0x37, 0x02, 0x00]);
    let result = look_for(&mut c, DeviceKind::Mouse).unwrap();
    sent.join().unwrap();
    assert_eq!(result.end, PairingEnd::Done);
    assert_eq!(result.code.unwrap().as_str(), "HFX-116");
}

#[test]
fn stops() {
    let h = Harness::start();
    let mut c = client(&h);
    // Another client's stop ends the call.
    let mut other = h.client(&["pairing"]);
    let sim = h.sim.clone();
    let stopper = thread::spawn(move || {
        wait_for(5, || commands(&sim).len() == 1);
        ask(&mut other, PairingStep::Stop, None).unwrap()
    });
    let result = ask(&mut c, PairingStep::Pair, Some(0x0296)).unwrap();
    assert_eq!(result.end, PairingEnd::Stopped);
    assert_eq!(stopper.join().unwrap().end, PairingEnd::Stopped);
    let pid = Some(0x0296);
    let wanted = [true, false].map(|start| pairing_command(start, Kind::Keyboard, pid));
    assert_eq!(commands(&h.sim), wanted);

    // So does the bridge's limit, and a client that goes.
    let result = look_for(&mut c, DeviceKind::Mouse).unwrap();
    assert_eq!(result.end, PairingEnd::TimedOut);
    assert_eq!(result.code.unwrap().as_str(), "HFX-116");
    let receiver_id = c.snapshot().unwrap().receivers[0].receiver_id.clone();
    let mut gone = UnixStream::connect(&h.socket).unwrap();
    let hello = json!({
        "client_id": "gone", "client_name": "Gone", "min_version": 1, "max_version": 1,
        "required_features": ["pairing"], "optional_features": [],
    });
    let params = json!({"receiver_id": receiver_id, "step": "look", "kind": "mouse"});
    for (id, method, params) in [("1", "hello", hello), ("2", "pairing", params)] {
        let request = json!({"id": id, "method": method, "params": params});
        write_frame(&mut gone, request.to_string().as_bytes()).unwrap();
    }
    read_frame(&mut gone).unwrap();
    wait_for(5, || commands(&h.sim).len() == 5);
    drop(gone);
    wait_for(5, || commands(&h.sim).len() == 6);
    let [look, stop] = [true, false].map(|start| pairing_command(start, Kind::Mouse, None));
    assert_eq!(commands(&h.sim)[2..], [look, stop, look, stop]);
}

#[test]
fn refused() {
    let h = Harness::start();
    let mut c = client(&h);
    // Not while an app holds a device.
    let keyboard = token(&mut c, Lane::Keyboard);
    let lease = common::lease(&mut c, &keyboard);
    let error = look_for(&mut c, DeviceKind::Mouse).unwrap_err();
    assert_eq!(error.code(), Some("HFX-114"));
    c.release_lease(&lease).unwrap();
    // Not a device the list lacks, or none, and a look wants a kind alone.
    let (pair, look) = (PairingStep::Pair, PairingStep::Look);
    for (step, pid, code) in [
        (pair, Some(0x1234), "HFX-115"),
        (PairingStep::Unpair, Some(0x1234), "HFX-115"),
        (pair, None, "HFX-103"),
        (look, None, "HFX-103"),
        (look, Some(0x0296), "HFX-103"),
    ] {
        let error = ask(&mut c, step, pid).unwrap_err();
        assert_eq!(error.code(), Some(code));
    }
    assert!(commands(&h.sim).is_empty());
    // One at a time, and an app can't take a device while it runs.
    let mut other = h.client(&["pairing", "native-routes", "settings"]);
    let token = token(&mut other, Lane::Pointer);
    let sim = h.sim.clone();
    let looking = thread::spawn(move || look_for(&mut c, DeviceKind::Mouse).unwrap());
    wait_for(5, || commands(&sim).len() == 1);
    let error = look_for(&mut other, DeviceKind::Keyboard).unwrap_err();
    assert_eq!(error.code(), Some("HFX-113"));
    let busy = other.acquire_lease(&token, LeaseDurationMs::new(30_000).unwrap());
    let busy = busy.unwrap();
    assert_eq!(busy.outcome, LeaseOutcome::Busy);
    assert_eq!(busy.holder.unwrap().as_str(), "Pairing");
    // Nor can one read a device's settings.
    let settings = Settings {
        receiver_id: other.snapshot().unwrap().receivers[0].receiver_id.clone(),
        product_id: 0x00cd,
        profile: None,
        set: None,
    };
    let call = Call::Settings(settings);
    let read = other.call::<SettingsResult>(call, Duration::from_secs(5));
    assert_eq!(read.unwrap_err().code(), Some("HFX-113"));
    assert_eq!(looking.join().unwrap().end, PairingEnd::TimedOut);
}

/// The product ids in the snapshot.
fn listed(c: &mut Client) -> Vec<u16> {
    let devices = &c.snapshot().unwrap().receivers[0].devices;
    devices.iter().map(|d| d.product_id).collect()
}

#[test]
fn unpairs() {
    let h = Harness::start();
    let mut c = client(&h);
    // Not while an app holds a device.
    let keyboard = token(&mut c, Lane::Keyboard);
    let lease = common::lease(&mut c, &keyboard);
    let error = ask(&mut c, PairingStep::Unpair, Some(0x0296)).unwrap_err();
    assert_eq!(error.code(), Some("HFX-114"));
    c.release_lease(&lease).unwrap();
    assert!(commands(&h.sim).is_empty());

    let unpaired = ask(&mut c, PairingStep::Unpair, Some(0x0296)).unwrap();
    assert_eq!(unpaired.end, PairingEnd::Done);
    assert_eq!(unpaired.answer.unwrap().bytes()[0], report::STATUS_SUCCESS);
    assert_eq!(commands(&h.sim)[0], unpair_command(0x0296));
    // The keyboard goes, and its battery too.
    wait_for(5, || listed(&mut c) == [0x00cd]);
    wait_for(5, || h.shown(0, Lane::Keyboard).is_none());
    // Paired again, it's back before it says anything.
    let pair = pairing_command(true, Kind::Keyboard, Some(0x0296));
    let sent = answer_later(&h.sim, pair, &[0x09, 0x36, 0x02]);
    let result = ask(&mut c, PairingStep::Pair, Some(0x0296)).unwrap();
    sent.join().unwrap();
    assert_eq!(result.end, PairingEnd::Done);
    wait_for(5, || listed(&mut c) == [0x00cd, 0x0296]);
    token(&mut c, Lane::Keyboard);
}

#[test]
fn lost_answers() {
    let h = Harness::start();
    let mut c = client(&h);
    h.sim.set_slots(0, false);
    // A look that has reported its start goes on.
    let look = pairing_command(true, Kind::Mouse, None);
    let sent = answer_later(&h.sim, look, &[0x05, 0x37, 0x02, 0x01, 0x00, 0xcd]);
    let result = look_for(&mut c, DeviceKind::Mouse).unwrap();
    sent.join().unwrap();
    assert_eq!((result.end, result.answer), (PairingEnd::Done, None));
    // Only the slots tell whether an unpair worked. Two reads get nothing.
    let result = ask(&mut c, PairingStep::Unpair, Some(0x0296)).unwrap();
    assert_eq!(result.code.unwrap().as_str(), "HFX-118");
    wait_for(5, || h.sim.unrouted(0).len() >= 5);
    assert_eq!(listed(&mut c), [0x00cd, 0x0296]);
    h.sim.set_slots(0, true);
    wait_for(5, || listed(&mut c) == [0x00cd]);
}
