// SPDX-License-Identifier: GPL-2.0-only

//! The settings a device keeps itself, read and written by name on the
//! simulated pair.

mod common;

use common::{Harness, token, until, wait_for};
use hfx_proto::client::{Client, ClientError};
use hfx_proto::framing::{read_frame, write_frame};
use hfx_proto::ids::ExchangeTimeoutMs;
use hfx_proto::messages::{Lane, Presence, SettingValues, Settings, SettingsResult};
use hfx_proto::report::{self, Report};
use hfx_proto::rpc::Call;
use serde_json::{Value, json};
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const MOUSE: u16 = 0x00cd;
const KEYBOARD: u16 = 0x0296;

/// A client for both, once both devices are up.
fn client(h: &Harness) -> Client {
    let mut c = h.client(&["settings", "native-routes"]);
    token(&mut c, Lane::Pointer);
    token(&mut c, Lane::Keyboard);
    c
}

/// Sets what `set` has and returns what the device has then.
fn ask(c: &mut Client, pid: u16, profile: Option<u8>, set: Value) -> Result<Value, ClientError> {
    let set: SettingValues = serde_json::from_value(set).unwrap();
    let params = Settings {
        receiver_id: c.snapshot().unwrap().receivers[0].receiver_id.clone(),
        product_id: pid,
        profile,
        set: (set != SettingValues::default()).then_some(set),
    };
    let result: SettingsResult = c.call(Call::Settings(params), Duration::from_secs(5))?;
    Ok(serde_json::to_value(result.settings).unwrap())
}

fn code(c: &mut Client, pid: u16, profile: Option<u8>, set: Value) -> String {
    let error = ask(c, pid, profile, set).unwrap_err();
    error.code().unwrap().to_owned()
}

/// The commands that reached a lane since its first `from`, as class, id
/// and arguments, without the bridge's battery queries.
fn sent(h: &Harness, lane: Lane, from: usize) -> Vec<String> {
    let hex = |r: &Report| {
        let end = report::ARGS + usize::from(r[report::DATA_SIZE]);
        let args: Vec<_> = r[report::ARGS..end]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        format!(
            "{:02x}:{:02x} {}",
            r[report::CLASS],
            r[report::COMMAND],
            args.join(" ")
        )
    };
    let requests = h.sim.requests(0, lane);
    let ours = requests[from..].iter().map(hex);
    ours.filter(|r| !r.starts_with("07:80") && !r.starts_with("07:84"))
        .collect()
}

fn count(h: &Harness, lane: Lane) -> usize {
    h.sim.requests(0, lane).len()
}

#[test]
fn mouse_settings() {
    let h = Harness::start();
    let mut c = client(&h);
    let from = count(&h, Lane::Pointer);
    // The profile that's on is 1. Nothing is known of its levels.
    let now = ask(&mut c, MOUSE, None, json!({})).unwrap();
    assert_eq!(now["charge-limit"], json!({"on": true, "percent": 80}));
    assert_eq!(now["tracking"], json!({"height": "medium"}));
    let reads = [
        "07:93 01 00 00",
        "02:a3 01 00",
        "02:a2 01 00",
        "0b:8b 00 04 00 00",
        "0b:85 00 04 00 00 00 00 00 00 00 00",
        "07:92 00",
    ];
    let all = sent(&h, Lane::Pointer, from);
    assert_eq!(all[0], "05:84 00");
    assert_eq!(all[1..], reads);

    let from = count(&h, Lane::Pointer);
    let set = json!({
        "smart-dimming": {"on": true, "to": 25},
        "reel-speed": "high",
        "acceleration": "medium",
        "charge-limit": {"on": false, "percent": 90},
        "tracking": {"lift_off": 26, "landing": 1},
    });
    let start = Instant::now();
    assert_eq!(ask(&mut c, MOUSE, None, set.clone()).unwrap(), set);
    // The charge limit was read once it had landed, and not before.
    assert!(start.elapsed() >= Duration::from_millis(200));
    let writes = [
        "05:84 00",
        "07:13 01 01 01",
        "02:23 01 04",
        "02:22 01 02",
        "07:12 5a",
        "0b:03 00 04 01",
        "0b:0b 00 04 04 00",
        "0b:05 00 04 19 00 00 00 00 00 00 00",
    ];
    let all = sent(&h, Lane::Pointer, from);
    assert_eq!(all[..writes.len()], writes);
    assert_eq!(all[writes.len()..], reads);

    // Another profile has its own levels, and the same charge limit.
    let set = json!({"reel-speed": "low", "tracking": {"height": "high"}});
    let from = count(&h, Lane::Pointer);
    let two = ask(&mut c, MOUSE, Some(2), set).unwrap();
    assert_eq!(two["reel-speed"], "low");
    assert_eq!(two["charge-limit"], json!({"on": false, "percent": 90}));
    let writes = ["02:23 02 00", "0b:03 00 04 01", "0b:0b 00 04 01 02"];
    assert_eq!(sent(&h, Lane::Pointer, from)[..3], writes);
    let one = ask(&mut c, MOUSE, Some(1), json!({})).unwrap();
    assert_eq!(one["reel-speed"], "high");
    assert_eq!(one["tracking"], json!({"height": "high"}));
}

#[test]
fn keyboard_settings() {
    let h = Harness::start();
    let mut c = client(&h);
    let from = count(&h, Lane::Keyboard);
    let set = json!({
        "idle-dimming": {"on": false, "minutes": 15},
        "power-saving": {"on": true, "minutes": 60},
    });
    assert_eq!(ask(&mut c, KEYBOARD, None, set.clone()).unwrap(), set);
    // The last byte of idle dimming goes back as it was read.
    let all = [
        "07:8b 00 00 00 00 00",
        "07:0b 00 00 03 84 14",
        "07:03 0e 10",
        "07:08 00 01",
        "07:8b 00 00 00 00 00",
        "07:88 00 00",
        "07:83 00 00",
    ];
    assert_eq!(sent(&h, Lane::Keyboard, from), all);
}

#[test]
fn refused_before_anything_is_sent() {
    let h = Harness::start();
    let mut c = client(&h);
    let from = [Lane::Pointer, Lane::Keyboard].map(|l| count(&h, l));
    for (pid, profile, set, why) in [
        (
            KEYBOARD,
            None,
            json!({"idle-dimming": {"on": true, "minutes": 16}}),
            "HFX-103",
        ),
        (
            KEYBOARD,
            None,
            json!({"power-saving": {"on": true, "minutes": 14}}),
            "HFX-103",
        ),
        (KEYBOARD, Some(1), json!({}), "HFX-103"),
        (KEYBOARD, None, json!({"reel-speed": "low"}), "HFX-108"),
        (
            MOUSE,
            None,
            json!({"smart-dimming": {"on": true, "to": 30}}),
            "HFX-103",
        ),
        (
            MOUSE,
            None,
            json!({"charge-limit": {"on": true, "percent": 101}}),
            "HFX-103",
        ),
        (
            MOUSE,
            None,
            json!({"tracking": {"lift_off": 27, "landing": 1}}),
            "HFX-103",
        ),
        (
            MOUSE,
            None,
            json!({"tracking": {"lift_off": 5, "landing": 5}}),
            "HFX-103",
        ),
        (MOUSE, Some(6), json!({}), "HFX-103"),
        (0x1234, None, json!({}), "HFX-108"),
    ] {
        assert_eq!(code(&mut c, pid, profile, set.clone()), why, "{set}");
    }
    // Asleep, once the bridge knows it, a device is left alone.
    h.sim.set_asleep(0, Lane::Pointer, true);
    let (mut other, route, lease) = common::leased(&h, &["native-routes"], Lane::Pointer);
    let query = report::build(0x1f, 0x00, 0x81, &[0, 0]);
    let timeout = ExchangeTimeoutMs::new(500).unwrap();
    other.transact(&lease, &route, &query, timeout).unwrap();
    until(&mut other, 5, |s| {
        common::presence_of(s, 0, Lane::Pointer) == Some(Presence::Asleep)
    });
    assert_eq!(code(&mut c, MOUSE, None, json!({})), "HFX-109");
    assert_eq!(sent(&h, Lane::Pointer, from[0]), ["00:81 00 00"]);
    assert!(sent(&h, Lane::Keyboard, from[1]).is_empty());
}

#[test]
fn asks_again_and_writes_once() {
    let h = Harness::start();
    let mut c = client(&h);
    let writes = |from| {
        let all = sent(&h, Lane::Keyboard, from);
        all.iter().filter(|r| r.starts_with("07:0b")).count()
    };
    let set = json!({"idle-dimming": {"on": true, "minutes": 7}});
    // The first read gets no answer, then busy, and the third time its own.
    let from = count(&h, Lane::Keyboard);
    h.sim.set_silent(0, Lane::Keyboard, 1);
    h.sim.set_busy(0, Lane::Keyboard, 1);
    let now = ask(&mut c, KEYBOARD, None, set.clone()).unwrap();
    assert_eq!(now["idle-dimming"], set["idle-dimming"]);
    assert_eq!(writes(from), 1);
    // One the device doesn't have is left out.
    h.sim.set_unsupported(0, Lane::Keyboard, &[(0x07, 0x88)]);
    let now = ask(&mut c, KEYBOARD, None, json!({})).unwrap();
    assert_eq!(now, set);
    h.sim.set_unsupported(0, Lane::Keyboard, &[]);
    // Silent all along, it's asked three times and nothing is written.
    let from = count(&h, Lane::Keyboard);
    h.sim.set_silent(0, Lane::Keyboard, 100);
    assert_eq!(code(&mut c, KEYBOARD, None, set.clone()), "HFX-109");
    assert_eq!(count(&h, Lane::Keyboard) - from, 3);
    h.sim.set_silent(0, Lane::Keyboard, 0);
    // Falling asleep before the write is the same.
    h.sim.set_asleep(0, Lane::Keyboard, true);
    assert_eq!(code(&mut c, KEYBOARD, None, set.clone()), "HFX-109");
    assert_eq!(writes(from), 0);
}

#[test]
fn written_but_not_read_back() {
    let h = Harness::start();
    let mut c = client(&h);
    let sim = h.sim.clone();
    let from = count(&h, Lane::Pointer);
    let sleeper = std::thread::spawn(move || {
        wait_for(5, || {
            let all = sim.requests(0, Lane::Pointer);
            all[from..]
                .iter()
                .any(|r| (r[report::CLASS], r[report::COMMAND]) == (0x07, 0x12))
        });
        std::thread::sleep(Duration::from_millis(20));
        sim.set_silent(0, Lane::Pointer, 100);
    });
    h.sim.set_unsupported(
        0,
        Lane::Pointer,
        &[(0x07, 0x93), (0x02, 0xa2), (0x02, 0xa3), (0x0b, 0x8b)],
    );
    let set = json!({"charge-limit": {"on": true, "percent": 70}});
    assert_eq!(code(&mut c, MOUSE, None, set), "HFX-110");
    sleeper.join().unwrap();
}

#[test]
fn finished_without_its_client() {
    let h = Harness::start();
    let mut c = client(&h);
    let receiver_id = c.snapshot().unwrap().receivers[0].receiver_id.clone();
    let from = count(&h, Lane::Pointer);
    let mut gone = UnixStream::connect(&h.socket).unwrap();
    let hello = json!({
        "client_id": "gone", "client_name": "Gone", "min_version": 1, "max_version": 1,
        "required_features": ["settings"], "optional_features": [],
    });
    let set = json!({
        "charge-limit": {"on": true, "percent": 60}, "tracking": {"lift_off": 9, "landing": 8},
    });
    let params = json!({"receiver_id": receiver_id, "product_id": MOUSE, "set": set});
    for (id, method, params) in [("1", "hello", hello), ("2", "settings", params)] {
        let request = json!({"id": id, "method": method, "params": params});
        write_frame(&mut gone, request.to_string().as_bytes()).unwrap();
    }
    read_frame(&mut gone).unwrap();
    wait_for(5, || !sent(&h, Lane::Pointer, from).is_empty());
    // One call at a time for a device. The other one is free.
    assert_eq!(code(&mut c, MOUSE, None, json!({})), "HFX-106");
    ask(&mut c, KEYBOARD, None, json!({})).unwrap();
    drop(gone);
    wait_for(5, || {
        ask(&mut c, MOUSE, None, json!({})).is_ok_and(|now| {
            now["tracking"] == set["tracking"] && now["charge-limit"] == set["charge-limit"]
        })
    });
}

#[test]
fn fits_between_frames() {
    // An app draws on the mouse without a pause, under its own lease, and
    // another changes settings. Every frame gets its answer.
    let h = Harness::start();
    let mut c = client(&h);
    let (mut app, route, lease) = common::leased(&h, &["native-routes"], Lane::Pointer);
    let stop = AtomicBool::new(false);
    let from = count(&h, Lane::Pointer);
    let frames = std::thread::scope(|s| {
        let drawing = s.spawn(|| {
            let mut frames = 0_u32;
            while !stop.load(Ordering::Relaxed) {
                let row = report::build(0x1f, 0x0f, 0x03, &[frames as u8; 44]);
                let timeout = ExchangeTimeoutMs::new(500).unwrap();
                let result = app.transact(&lease, &route, &row, timeout).unwrap();
                let answer = result.response.expect("every frame is answered");
                assert_eq!(answer.bytes()[report::ARGS..], row[report::ARGS..]);
                frames += 1;
            }
            frames
        });
        for (i, height) in ["low", "high", "medium"].iter().cycle().take(6).enumerate() {
            let set = json!({"tracking": {"height": height}, "charge-limit": {"on": true, "percent": 50 + i}});
            let now = ask(&mut c, MOUSE, None, set.clone()).unwrap();
            assert_eq!(
                (&now["tracking"], &now["charge-limit"]),
                (&set["tracking"], &set["charge-limit"])
            );
        }
        stop.store(true, Ordering::Relaxed);
        drawing.join().unwrap()
    });
    // The frames go out between our commands, not after them all.
    let all = sent(&h, Lane::Pointer, from);
    let frame = |r: &String| r.starts_with("0f:03");
    let ours = all.iter().filter(|r| !frame(r)).count();
    let between = all.windows(2).filter(|w| !frame(&w[0]) && frame(&w[1]));
    assert!(between.count() * 4 > ours * 3, "{all:#?}");
    assert!(frames > 100, "{frames}");
}

#[test]
fn needs_the_feature() {
    let h = Harness::start();
    let mut c = client(&h);
    let extras = |c: &mut Client| {
        let devices = c.snapshot().unwrap().receivers[0].devices.clone();
        devices.into_iter().map(|d| d.extras).collect::<Vec<_>>()
    };
    let all = extras(&mut c);
    let profiles: Vec<_> = all
        .iter()
        .flatten()
        .map(|e| (e.settings.len(), e.profiles))
        .collect();
    assert_eq!(profiles, [(5, 5), (2, 0)]);
    let mut old = h.client(&["native-routes"]);
    assert_eq!(extras(&mut old), [None, None]);
    assert_eq!(code(&mut old, MOUSE, None, json!({})), "HFX-102");
}
