// SPDX-License-Identifier: GPL-2.0-only

//! The settings a device keeps itself, read and written by name. The
//! commands are the ones Synapse sends. Each goes through the queue on its
//! own, without a lease, so an app's frames go out in between.

use crate::bridge::{Bridge, OWN_TIMEOUT_MS, Origin};
use crate::methods::{error, reply};
use crate::server::{Conn, Parked};
use crate::transport::Failure;
use hfx_proto::errors::ErrorCode;
use hfx_proto::ids::RequestId;
use hfx_proto::messages::{
    ChargeLimit, Lane, Level, Presence, Setting, SettingValues, Settings, SettingsResult,
    SmartDimming, Timer, Tracking,
};
use hfx_proto::report::{self, Report};
use std::collections::VecDeque;

/// A read that got busy or no answer goes out again, this often in all.
const TRIES: u8 = 3;
const AGAIN_MS: u64 = 50;
/// For about 100 ms after a new charge limit the 35K answers its read with
/// busy and no value.
const CHARGE_LIMIT_MS: u64 = 200;
/// The mouse's sensor in the tracking commands.
const SENSOR: u8 = 4;
const ONE_HEIGHT: u8 = 1;
const TWO_HEIGHTS: u8 = 4;
const DIM_TO: [u8; 3] = [50, 25, 0];
const LEVELS: [Level; 3] = [Level::Low, Level::Medium, Level::High];

/// One `settings` call. It goes on when its connection closes: a change of
/// several commands isn't left half made.
pub(crate) struct SettingsRun {
    conn: u64,
    id: RequestId,
    pub rx: u64,
    pub lane: Lane,
    pid: u16,
    settings: Vec<Setting>,
    set: SettingValues,
    profile: Option<u8>,
    /// What still goes out, and how long each waits first.
    todo: VecDeque<(Report, u64)>,
    /// The reads the writes need are done, and `todo` has the rest.
    planned: bool,
    tries: u8,
    answers: Vec<Report>,
    wrote: bool,
    pub due: u64,
}

fn command(class: u8, id: u8, args: &[u8]) -> Report {
    // The worker puts in the lane's transaction id.
    report::build(0x1f, class, id, args)
}

fn level(step: u8, value: u8) -> Option<Level> {
    let i = usize::from(value / step);
    LEVELS
        .get(i)
        .copied()
        .filter(|_| value.is_multiple_of(step))
}

/// Whether every value is one the settings take.
fn in_range(v: &SettingValues) -> bool {
    v.idle_dimming.is_none_or(|t| (1..=15).contains(&t.minutes))
        && v.power_saving
            .is_none_or(|t| (15..=60).contains(&t.minutes))
        && v.smart_dimming.is_none_or(|s| DIM_TO.contains(&s.to))
        && v.charge_limit.is_none_or(|c| c.percent <= 100)
        && v.tracking.is_none_or(|t| match t {
            Tracking::One { .. } => true,
            Tracking::Two { lift_off, landing } => {
                lift_off <= 26 && landing >= 1 && landing < lift_off
            }
        })
}

/// The settings that have a value.
fn named(v: &SettingValues) -> impl Iterator<Item = Setting> {
    [
        (Setting::IdleDimming, v.idle_dimming.is_some()),
        (Setting::PowerSaving, v.power_saving.is_some()),
        (Setting::SmartDimming, v.smart_dimming.is_some()),
        (Setting::ReelSpeed, v.reel_speed.is_some()),
        (Setting::Acceleration, v.acceleration.is_some()),
        (Setting::ChargeLimit, v.charge_limit.is_some()),
        (Setting::Tracking, v.tracking.is_some()),
    ]
    .into_iter()
    .filter_map(|(s, there)| there.then_some(s))
}

/// The commands that set `v`. A setting kept per profile needs to know
/// which, and idle dimming the last byte of its read: Synapse sends that
/// back as it was. Without them it's left as it is.
fn writes(v: &SettingValues, profile: Option<u8>, tail: Option<u8>) -> Vec<Report> {
    let mut out = Vec::new();
    let seconds = |t: Timer| (t.minutes * 60).to_be_bytes();
    if let (Some(t), Some(tail)) = (v.idle_dimming, tail) {
        let [high, low] = seconds(t);
        out.push(command(0x07, 0x0b, &[0, t.on.into(), high, low, tail]));
    }
    if let Some(t) = v.power_saving {
        out.push(command(0x07, 0x03, &seconds(t)));
        out.push(command(0x07, 0x08, &[0, t.on.into()]));
    }
    if let Some(p) = profile {
        if let Some(s) = v.smart_dimming {
            let to = DIM_TO.iter().position(|to| *to == s.to).unwrap_or(0);
            out.push(command(0x07, 0x13, &[p, s.on.into(), to as u8]));
        }
        if let Some(l) = v.reel_speed {
            out.push(command(0x02, 0x23, &[p, 2 * l as u8]));
        }
        if let Some(l) = v.acceleration {
            out.push(command(0x02, 0x22, &[p, 2 * l as u8]));
        }
    }
    if let Some(c) = v.charge_limit {
        out.push(command(0x07, 0x12, &[u8::from(c.on) << 7 | c.percent]));
    }
    if let Some(t) = v.tracking {
        out.push(command(0x0b, 0x03, &[0, SENSOR, 1]));
        match t {
            Tracking::One { height } => {
                let args = [0, SENSOR, ONE_HEIGHT, height as u8];
                out.push(command(0x0b, 0x0b, &args));
            }
            Tracking::Two { lift_off, landing } => {
                out.push(command(0x0b, 0x0b, &[0, SENSOR, TWO_HEIGHTS, 0]));
                let args = [0, SENSOR, lift_off - 1, landing - 1, 0, 0, 0, 0, 0, 0];
                out.push(command(0x0b, 0x05, &args));
            }
        }
    }
    out
}

fn reads(setting: Setting, profile: Option<u8>) -> Vec<Report> {
    let kept = |class, id, size| {
        let ask = |p| command(class, id, &[p, 0, 0][..size]);
        profile.map(ask).into_iter().collect()
    };
    match setting {
        Setting::IdleDimming => vec![command(0x07, 0x8b, &[0; 5])],
        Setting::PowerSaving => [0x88, 0x83].map(|id| command(0x07, id, &[0; 2])).into(),
        Setting::SmartDimming => kept(0x07, 0x93, 3),
        Setting::ReelSpeed => kept(0x02, 0xa3, 2),
        Setting::Acceleration => kept(0x02, 0xa2, 2),
        Setting::ChargeLimit => vec![command(0x07, 0x92, &[0])],
        Setting::Tracking => vec![
            command(0x0b, 0x8b, &[0, SENSOR, 0, 0]),
            command(0x0b, 0x85, &[0, SENSOR, 0, 0, 0, 0, 0, 0, 0, 0]),
        ],
    }
}

/// The arguments of the answer to a read, when it was a success and has as
/// many as the value needs.
fn answer<const N: usize>(answers: &[Report], class: u8, id: u8) -> Option<[u8; N]> {
    let r = answers.iter().find(|r| {
        (r[report::CLASS], r[report::COMMAND]) == (class, id)
            && r[report::STATUS] == report::STATUS_SUCCESS
            && usize::from(r[report::DATA_SIZE]) >= N
    })?;
    r[report::ARGS..][..N].try_into().ok()
}

fn timer(on: u8, high: u8, low: u8) -> Timer {
    Timer {
        on: on != 0,
        minutes: (u16::from_be_bytes([high, low]).saturating_add(30)) / 60,
    }
}

/// What the answers say. A setting without one, or with a value it has no
/// name for, is left out.
fn values(a: &[Report]) -> SettingValues {
    let heights = |b: [u8; 5]| {
        Some(Tracking::Two {
            lift_off: b[3].checked_add(1)?,
            landing: b[4].checked_add(1)?,
        })
    };
    SettingValues {
        idle_dimming: answer(a, 0x07, 0x8b)
            .map(|[_, on, high, low, _]: [u8; 5]| timer(on, high, low)),
        power_saving: answer(a, 0x07, 0x88)
            .zip(answer(a, 0x07, 0x83))
            .map(|([_, on], [high, low])| timer(on, high, low)),
        smart_dimming: answer(a, 0x07, 0x93).and_then(|[_, on, to]| {
            let to = *DIM_TO.get(usize::from(to))?;
            Some(SmartDimming { on: on != 0, to })
        }),
        reel_speed: answer(a, 0x02, 0xa3).and_then(|[_, l]| level(2, l)),
        acceleration: answer(a, 0x02, 0xa2).and_then(|[_, l]| level(2, l)),
        charge_limit: answer(a, 0x07, 0x92).map(|[v]| ChargeLimit {
            on: v & 0x80 != 0,
            percent: v & 0x7f,
        }),
        // Any other mode is a surface Synapse was taught.
        tracking: answer(a, 0x0b, 0x8b).and_then(|[_, _, mode, l]| match mode {
            ONE_HEIGHT => level(1, l).map(|height| Tracking::One { height }),
            TWO_HEIGHTS => answer(a, 0x0b, 0x85).and_then(heights),
            _ => None,
        }),
    }
}

impl SettingsRun {
    /// The writes, and a read of each setting after them. The charge
    /// limit's comes last, for its wait.
    fn plan(&mut self) {
        let on = answer(&self.answers, 0x05, 0x84).map(|[p]| p);
        let profile = self.profile.or(on);
        let tail = answer(&self.answers, 0x07, 0x8b).map(|[.., t]: [u8; 5]| t);
        let writes = writes(&self.set, profile, tail);
        self.todo.extend(writes.into_iter().map(|w| (w, 0)));
        self.settings.sort_by_key(|s| *s == Setting::ChargeLimit);
        for s in &self.settings {
            let limit = *s == Setting::ChargeLimit && self.set.charge_limit.is_some();
            let wait = if limit { CHARGE_LIMIT_MS } else { 0 };
            self.todo
                .extend(reads(*s, profile).into_iter().map(|r| (r, wait)));
        }
        self.answers.clear();
        self.planned = true;
    }
}

impl Bridge {
    pub(crate) fn settings(&mut self, conn: &mut Conn, id: RequestId, params: &Settings) {
        match self.settings_run(conn.id, &id, params) {
            Ok(run) => {
                conn.parked = Some(Parked::Job);
                self.settings.push(run);
            }
            Err(code) => error(conn, &id, code),
        }
    }

    fn settings_run(
        &self,
        conn: u64,
        id: &RequestId,
        params: &Settings,
    ) -> Result<SettingsRun, ErrorCode> {
        let mut receivers = self.receivers.iter();
        let (&rx, r) = receivers
            .find(|(_, r)| r.id == params.receiver_id.as_str())
            .ok_or(ErrorCode::NothingSent)?;
        let mut devices = r.lanes.iter().flatten();
        let d = devices
            .find(|d| d.pid == params.product_id)
            .ok_or(ErrorCode::NotControllable)?;
        let extras = d.entry.and_then(|e| e.extras());
        let extras = extras.ok_or(ErrorCode::NotControllable)?;
        let set = params.set.unwrap_or_default();
        if extras.settings.is_empty() || named(&set).any(|s| !extras.settings.contains(&s)) {
            return Err(ErrorCode::NotControllable);
        }
        if params.profile.is_some_and(|p| p > extras.profiles) || !in_range(&set) {
            return Err(ErrorCode::InvalidRequest);
        }
        if self.pairing_on(rx).is_some() {
            return Err(ErrorCode::PairingRunning);
        }
        // A sleeping device isn't woken, and one without a route can't be
        // reached.
        if d.token.is_none() || d.presence == Presence::Asleep {
            return Err(ErrorCode::NothingSent);
        }
        let here = |r: u64, lane| (r, lane) == (rx, d.lane);
        let running = self.settings.iter().any(|s| here(s.rx, s.lane))
            || self.jobs.values().any(|p| {
                let own = matches!(p.origin, Origin::Settings(_) | Origin::Bench { .. });
                own && here(p.rx, p.lane)
            });
        if running {
            return Err(ErrorCode::Busy);
        }
        let mut todo = VecDeque::new();
        if extras.profiles > 0 && params.profile.is_none() {
            todo.push_back((command(0x05, 0x84, &[0]), 0));
        }
        if set.idle_dimming.is_some() {
            todo.extend(
                reads(Setting::IdleDimming, None)
                    .into_iter()
                    .map(|r| (r, 0)),
            );
        }
        Ok(SettingsRun {
            conn,
            id: id.clone(),
            rx,
            lane: d.lane,
            pid: d.pid,
            settings: extras.settings,
            set,
            profile: params.profile,
            todo,
            planned: false,
            tries: 0,
            answers: Vec::new(),
            wrote: false,
            due: self.now,
        })
    }

    /// Sends the next command of every call that isn't waiting.
    pub(crate) fn run_settings(&mut self) {
        let now = self.now;
        for run in self
            .settings
            .extract_if(.., |r| r.due <= now)
            .collect::<Vec<_>>()
        {
            self.settings_next(Box::new(run));
        }
    }

    fn settings_next(&mut self, mut run: Box<SettingsRun>) {
        if run.todo.is_empty() && !run.planned {
            run.plan();
        }
        let Some((request, wait)) = run.todo.front_mut() else {
            return self.settings_end(&run);
        };
        if *wait > 0 {
            run.due = self.now + std::mem::take(wait);
            return self.settings.push(*run);
        }
        let (request, rx, lane) = (*request, run.rx, run.lane);
        let device = self.receivers.get(&rx).and_then(|r| r.device(lane));
        if device.is_none_or(|d| d.pid != run.pid) {
            return self.settings_end(&run);
        }
        let origin = Origin::Settings(run);
        if let Err(Origin::Settings(run)) =
            self.submit(rx, lane, request, OWN_TIMEOUT_MS, 0, origin)
        {
            self.settings_end(&run);
        }
    }

    pub(crate) fn settings_answered(
        &mut self,
        mut run: Box<SettingsRun>,
        result: Result<Report, Failure>,
    ) {
        let Some((request, _)) = run.todo.pop_front() else {
            return;
        };
        let status = result.as_ref().ok().map(|r| r[report::STATUS]);
        let asleep = status == Some(report::STATUS_TIMEOUT);
        if asleep || matches!(result, Err(Failure::NotSent(_))) {
            return self.settings_end(&run);
        }
        if !report::is_query(&request) {
            // Written once, whatever came back. The read after it tells.
            run.wrote = true;
            return self.settings_next(run);
        }
        run.tries += 1;
        if run.tries < TRIES && status.is_none_or(|s| s == report::STATUS_BUSY) {
            run.todo.push_front((request, AGAIN_MS));
            return self.settings_next(run);
        }
        run.tries = 0;
        match result {
            Ok(response) => run.answers.push(response),
            // Not there any more. Asking on would hold up the other device.
            Err(_) => return self.settings_end(&run),
        }
        self.settings_next(run);
    }

    /// Answers with what the device said, or with why it said nothing.
    fn settings_end(&mut self, run: &SettingsRun) {
        let Some(conn) = self.conns.get_mut(&run.conn) else {
            return;
        };
        conn.parked = None;
        let settings = values(&run.answers);
        if run.planned && settings != SettingValues::default() {
            return reply(conn, &run.id, &SettingsResult { settings });
        }
        let code = if run.wrote {
            ErrorCode::MayHaveBeenSent
        } else {
            ErrorCode::NothingSent
        };
        error(conn, &run.id, code);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hfx_proto::devices::{PROFILES, check_command, device};

    #[test]
    fn commands_are_in_the_lists() {
        // Every value there is goes out as commands the device's own list
        // has, and reads back as the same value.
        let timer = |minutes| Some(Timer { on: true, minutes });
        for i in 0..3_u8 {
            let l = LEVELS[usize::from(i)];
            let keyboard = SettingValues {
                idle_dimming: timer(1 + 7 * u16::from(i)),
                power_saving: timer(15 + 22 * u16::from(i)),
                ..SettingValues::default()
            };
            let mouse = SettingValues {
                smart_dimming: Some(SmartDimming {
                    on: i > 0,
                    to: DIM_TO[usize::from(i)],
                }),
                reel_speed: Some(l),
                acceleration: Some(l),
                charge_limit: Some(ChargeLimit {
                    on: i > 0,
                    percent: 50 * i,
                }),
                tracking: Some(Tracking::One { height: l }),
                ..SettingValues::default()
            };
            for (pid, set) in [(0x0296, keyboard), (0x00cd, mouse)] {
                assert!(in_range(&set));
                let d = device(pid).unwrap();
                let settings = d.extras().unwrap().settings;
                assert!(named(&set).eq(settings.iter().copied()));
                let ask = settings.iter().flat_map(|s| reads(*s, Some(PROFILES)));
                for c in writes(&set, Some(PROFILES), Some(0x14))
                    .into_iter()
                    .chain(ask)
                {
                    assert_eq!(check_command(d, &c), Ok(()), "{:02x?}", &c[..20]);
                }
            }
        }
    }

    #[test]
    fn unnamed_values_are_left_out() {
        let said = |class, id, args: &[u8]| {
            let mut r = command(class, id, args);
            r[report::STATUS] = report::STATUS_SUCCESS;
            r
        };
        // A taught surface, a level between two, and an answer too short.
        let answers = [
            said(0x0b, 0x8b, &[0, SENSOR, 2, 0]),
            said(0x02, 0xa3, &[1, 3]),
            said(0x07, 0x93, &[1, 1]),
        ];
        assert_eq!(values(&answers), SettingValues::default());
        // OpenRazer sets the timer in seconds.
        let minutes = |s: u16| timer(1, s.to_be_bytes()[0], s.to_be_bytes()[1]).minutes;
        assert_eq!([60, 89, 90, 900, 0].map(minutes), [1, 1, 2, 15, 0]);
    }
}
