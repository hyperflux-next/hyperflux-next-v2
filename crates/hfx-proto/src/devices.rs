// SPDX-License-Identifier: GPL-2.0-only

//! What the bridge, the CLI and the OpenRazer route code know about the
//! receiver and its children.
//!
//! devices.toml at the repository root is the readable catalog. This table
//! must say the same thing. tests/test_device_tables.py compares them.
//! Keep each `Device { ... }` literal in the layout used below (one field
//! per line, hex ids as `0x....`, commands as `cmd(0x.., 0x.., &[..])` or
//! the name of a shared `&[Command]` list).

use crate::messages::{DeviceKind, Extras, Lane, Setting, Support};
use crate::report::{self, Report};

pub struct Receiver {
    pub vendor_id: u16,
    pub product_id: u16,
    pub name: &'static str,
    pub pointer_lane_selector: u8,
    pub keyboard_lane_selector: u8,
}

pub const RECEIVER: Receiver = Receiver {
    vendor_id: 0x1532,
    product_id: 0x00cf,
    name: "Razer HyperFlux V2",
    pointer_lane_selector: 0x1f,
    keyboard_lane_selector: 0x9f,
};

/// The bridge's read-only queries to the receiver itself, for `hyperfluxctl
/// probe receiver`: transaction id, class, command, data size. Other Razer
/// receivers answer 00:bf with their slots on 0x08 and 0x88 (OpenRazer
/// #1892) or 0x3f (#2817), and 00:c5 on 0x1f with a lane's product (#1892).
/// The HyperFlux V2 answers 00:bf on all three, and the bridge asks it on
/// 0x08 and 0x3f to name the devices.
pub const RECEIVER_PROBES: [(u8, u8, u8, u8); 4] = [
    (0x08, 0x00, 0xbf, 49),
    (0x88, 0x00, 0xbf, 49),
    (0x3f, 0x00, 0xbf, 31),
    (0x1f, 0x00, 0xc5, 3),
];

#[must_use]
pub fn receiver_probe(i: usize) -> Option<Report> {
    let (tx, class, command, size) = *RECEIVER_PROBES.get(i)?;
    let args = &[0; 49][..usize::from(size)];
    Some(report::build(tx, class, command, args))
}

/// The longest a look or pair runs before the bridge stops it. The
/// receiver gives up after 60 s, and its own time-out should come first.
pub const PAIRING_LIMIT_MS: u64 = 65_000;

/// A pairing command as Synapse sends it to this receiver and OpenRazer to
/// the HyperPolling dongle: look for devices (00:46), or pair one by its
/// wireless id (00:41). 1 starts, 4 stops. They go on 0x08, where 00:bf is
/// answered. For a keyboard Synapse sets the transaction id's high bit
/// (0x88): on 0x08 a look finds only the mouse.
#[must_use]
pub fn pairing_command(start: bool, kind: Kind, pair: Option<u16>) -> Report {
    let step = if start { 0x01 } else { 0x04 };
    let tx = if kind == Kind::Keyboard { 0x88 } else { 0x08 };
    match pair {
        Some(pid) => {
            let [high, low] = pid.to_be_bytes();
            report::build(tx, 0x00, 0x41, &[step, high, low])
        }
        None => report::build(tx, 0x00, 0x46, &[step]),
    }
}

/// The slot a look or pair for this device goes to.
#[must_use]
pub fn pairing_kind(product_id: Option<u16>) -> Kind {
    product_id.and_then(device).map_or(Kind::Mouse, |d| d.kind)
}

/// Unpairs a device by its wireless id (00:42), on 0x08 like the others.
#[must_use]
pub fn unpair_command(pid: u16) -> Report {
    report::build(0x08, 0x00, 0x42, &pid.to_be_bytes())
}

/// Only tested and checked devices can be paired or unpaired.
#[must_use]
pub fn pairable(product_id: u16) -> bool {
    device(product_id).is_some_and(|d| d.tier != Tier::Listed)
}

/// Whether a request goes to the receiver itself, without a lane selector:
/// one of the probes, or a pairing command for a device that can be paired.
#[must_use]
pub fn to_receiver(request: &Report) -> bool {
    let probe = (0..RECEIVER_PROBES.len()).any(|i| receiver_probe(i) == Some(*request));
    let pid = u16::from_be_bytes([request[report::ARGS + 1], request[report::ARGS + 2]]);
    let pairs = [None, pairable(pid).then_some(pid)];
    let kinds = [Kind::Mouse, Kind::Keyboard];
    let command = |start, p| kinds.map(|k| pairing_command(start, k, p));
    let pairing = |start| pairs.iter().any(|p| command(start, *p).contains(request));
    let unpair = u16::from_be_bytes([request[report::ARGS], request[report::ARGS + 1]]);
    let unpairs = pairable(unpair) && *request == unpair_command(unpair);
    probe || pairing(true) || pairing(false) || unpairs
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
}

impl Kind {
    #[must_use]
    pub const fn lane(self) -> Lane {
        match self {
            Self::Mouse => Lane::Pointer,
            Self::Keyboard => Lane::Keyboard,
        }
    }

    #[must_use]
    pub const fn wire(self) -> DeviceKind {
        match self {
            Self::Mouse => DeviceKind::Mouse,
            Self::Keyboard => DeviceKind::Keyboard,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tier {
    /// Verified on real hardware through the receiver.
    Tested,
    /// Razer lists it for the receiver, OpenRazer 3.12.5 or OpenRGB 1.1
    /// drives it, and the entry matches theirs. Not tried through the
    /// receiver.
    Checked,
    /// Razer lists it, but neither OpenRazer 3.12.5 nor OpenRGB 1.1 can
    /// drive it.
    Listed,
}

/// How the status bytes of a passive report map to a charging state. Only
/// decoders checked on hardware exist. A tested or checked device without
/// one is asked 07/84 instead, and its answer is read as OpenRazer reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChargeDecoder {
    /// Pointer status: charge byte 1 is charging, charge 0 with power byte 0
    /// (off the mat) is discharging, and anything else is unknown. A queried
    /// 07/84 answer other than 0 also means charging.
    MouseStatus,
    /// Keyboard status: word power<<8|charge 0x0101 or 0x0001 = charging,
    /// 0x0000 = discharging, anything else unknown. Queried 07/84 answers
    /// are ignored (the keyboard says 0 while full on its cable).
    KeyboardStatus,
    /// No passive decoder: a queried 07/84 answer other than 0 means
    /// charging, and 0 only ends a charging reading.
    None,
}

pub struct OpenRazer {
    /// Kernel driver that binds the virtual device.
    pub driver: &'static str,
    /// Daemon class instantiated for the wireless product id.
    pub class: &'static str,
    /// The daemon's EVENT_FILE_REGEX for this class, if it has one.
    pub event_file_regex: Option<&'static str>,
    /// Transaction id OpenRazer uses for get_serial on this device.
    pub serial_transaction_id: u8,
    /// An Fn lighting combination puts the keyboard on onboard slot 2, and
    /// OpenRazer's saved effects don't show there on their own.
    pub onboard_lighting: bool,
    /// Suffix of the /dev/input/by-id link our udev rule adds on receiver
    /// interface 1 so OpenRazer finds key presses (keyboards only). The full
    /// name is `hyperflux-next-<ID_PATH_TAG>-<suffix>`.
    pub key_event_link: Option<&'static str>,
}

/// One allowed command: class, id, and the data sizes apps send with it.
pub struct Command {
    pub class: u8,
    pub id: u8,
    pub sizes: &'static [u8],
}

const fn cmd(class: u8, id: u8, sizes: &'static [u8]) -> Command {
    Command { class, id, sizes }
}

/// For a device that runs on a replaceable battery. No USB device has this
/// product id.
pub const NO_CABLE: u16 = 0;

pub struct Device {
    /// Product id through the receiver (the device's wireless id).
    pub product_id: u16,
    /// Product id when plugged in by cable, or `NO_CABLE`.
    pub wired_product_id: u16,
    pub kind: Kind,
    /// Name OpenRazer gives the wireless device, without "(Wireless)", or
    /// OpenRGB's name when OpenRazer doesn't know it.
    pub name: &'static str,
    pub tier: Tier,
    pub charge: ChargeDecoder,
    /// The wait before the first read the bridge starts learning from.
    /// Shorter than 6 ms only with bench results from the device.
    pub first_get_delay_us: u16,
    pub openrazer: Option<OpenRazer>,
    /// The commands OpenRazer or OpenRGB send to this device, and the
    /// settings recorded from Synapse on it. Anything else is refused
    /// before it reaches the receiver.
    pub commands: &'static [Command],
}

// The Basilisk V3 Pro, its 35K model and the 35K's Phantom Green Edition
// share their OpenRazer attributes and OpenRGB's 1x13 matrix. For 0f/03,
// OpenRGB sends whole rows (5 bytes of header and 3 per LED) and OpenRazer
// pads each row to 71. The 35K's own list adds the settings recorded from
// Synapse on it.
const BASILISK_V3_PRO: &[Command] = &[
    cmd(0x00, 0x04, &[2]),
    cmd(0x00, 0x05, &[1]),
    cmd(0x00, 0x81, &[2]),
    cmd(0x00, 0x82, &[22]),
    cmd(0x00, 0x84, &[2]),
    cmd(0x00, 0x85, &[1]),
    cmd(0x00, 0x86, &[2]),
    cmd(0x02, 0x14, &[2]),
    cmd(0x02, 0x16, &[2]),
    cmd(0x02, 0x17, &[2]),
    cmd(0x02, 0x84, &[80]),
    cmd(0x02, 0x8c, &[10, 80]),
    cmd(0x02, 0x94, &[2]),
    cmd(0x02, 0x96, &[2]),
    cmd(0x02, 0x97, &[2]),
    cmd(0x04, 0x05, &[7]),
    cmd(0x04, 0x06, &[38]),
    cmd(0x04, 0x85, &[7]),
    cmd(0x04, 0x86, &[38]),
    cmd(0x07, 0x01, &[1]),
    cmd(0x07, 0x03, &[2]),
    cmd(0x07, 0x80, &[2]),
    cmd(0x07, 0x81, &[1]),
    cmd(0x07, 0x83, &[2]),
    cmd(0x07, 0x84, &[2]),
    cmd(0x0f, 0x02, &[6, 9, 12]),
    cmd(0x0f, 0x03, &[44, 71]),
    cmd(0x0f, 0x04, &[3]),
    cmd(0x0f, 0x80, &[80]),
    cmd(0x0f, 0x81, &[80]),
    cmd(0x0f, 0x84, &[3]),
];

pub const DEVICES: &[Device] = &[
    Device {
        product_id: 0x007b,
        wired_product_id: 0x007a,
        kind: Kind::Mouse,
        name: "Razer Viper Ultimate",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerViperUltimateWireless",
            event_file_regex: Some(".*Razer_Razer_Viper_Ultimate_Dongle-if0(1|2)-event-kbd"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x03, 0x01, &[5]),
            cmd(0x03, 0x10, &[1]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[8, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x0083,
        wired_product_id: NO_CABLE,
        kind: Kind::Mouse,
        name: "Razer Basilisk X HyperSpeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerBasiliskXHyperSpeed",
            event_file_regex: Some(".*Razer_Basilisk_X_HyperSpeed-if0(1|2)-event-kbd"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x0088,
        wired_product_id: 0x0086,
        kind: Kind::Mouse,
        name: "Razer Basilisk Ultimate",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerBasiliskUltimateReceiver",
            event_file_regex: Some(".*Razer_Basilisk_Ultimate_Dongle-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x03, 0x01, &[5]),
            cmd(0x03, 0x10, &[1]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[47, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x009c,
        wired_product_id: NO_CABLE,
        kind: Kind::Mouse,
        name: "Razer DeathAdder V2 X HyperSpeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerDeathAdderV2XHyperSpeed",
            event_file_regex: Some(
                ".*Razer_DeathAdder_V2_X_HyperSpeed_000000000000-if0(1|2)-event-kbd",
            ),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00a6,
        wired_product_id: 0x00a5,
        kind: Kind::Mouse,
        name: "Razer Viper V2 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerViperV2ProWireless",
            event_file_regex: Some(
                ".*usb-Razer_Razer_Viper_V2_Pro_000000000000-if0(1|2)-event-kbd",
            ),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00a8,
        wired_product_id: 0x00a7,
        kind: Kind::Mouse,
        name: "Razer Naga V2 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerNagaV2ProWireless",
            event_file_regex: None,
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x03, 0x01, &[5]),
            cmd(0x03, 0x0a, &[1]),
            cmd(0x03, 0x0d, &[3, 7, 10]),
            cmd(0x03, 0x10, &[1]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[11, 14]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x00ab,
        wired_product_id: 0x00aa,
        kind: Kind::Mouse,
        name: "Razer Basilisk V3 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerBasiliskV3ProWireless",
            event_file_regex: Some(".*Razer_Basilisk_V3_Pro_000000000000-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: BASILISK_V3_PRO,
    },
    Device {
        product_id: 0x00b0,
        wired_product_id: 0x00af,
        kind: Kind::Mouse,
        name: "Razer Cobra Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerCobraProWireless",
            event_file_regex: Some(".*usb-Razer_Razer_Cobra_Pro-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[38]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x00b7,
        wired_product_id: 0x00b6,
        kind: Kind::Mouse,
        name: "Razer DeathAdder V3 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerDeathAdderV3ProWireless",
            event_file_regex: Some(
                ".*usb-Razer_Razer_DeathAdder_V3_Pro_000000000000-if0(1|2)-event-kbd",
            ),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00bf,
        wired_product_id: 0x00be,
        kind: Kind::Mouse,
        name: "Razer DeathAdder V4 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerDeathAdderV4ProWireless",
            event_file_regex: Some(".*usb-Razer_DeathAdder_V4_Pro_[0-9A-F]+-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x40, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0xc0, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00c1,
        wired_product_id: 0x00c0,
        kind: Kind::Mouse,
        name: "Razer Viper V3 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerViperV3ProWireless",
            event_file_regex: Some(".*usb-Razer_Razer_Viper_V3_Pro-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x40, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0xc0, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x10, &[1]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00c5,
        wired_product_id: 0x00c4,
        kind: Kind::Mouse,
        name: "Razer DeathAdder V3 HyperSpeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerDeathAdderV3HyperSpeedWireless",
            event_file_regex: Some(
                ".*usb-Razer_Razer_DeathAdder_V3_HyperSpeed_000000000000-if0(1|2)-event-kbd",
            ),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
        ],
    },
    Device {
        product_id: 0x00cd,
        wired_product_id: 0x00cc,
        kind: Kind::Mouse,
        name: "Razer Basilisk V3 Pro 35K",
        tier: Tier::Tested,
        charge: ChargeDecoder::MouseStatus,
        first_get_delay_us: 3_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerBasiliskV3Pro35KWireless",
            event_file_regex: Some(".*Razer_Basilisk_V3_Pro_35K_000000000000-if0(1|2)-event-kbd"),
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x05, &[1]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x85, &[1]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x0c, &[10, 80]),
            cmd(0x02, 0x14, &[2]),
            cmd(0x02, 0x16, &[2]),
            cmd(0x02, 0x17, &[2]),
            cmd(0x02, 0x22, &[2]),
            cmd(0x02, 0x23, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x02, 0x94, &[2]),
            cmd(0x02, 0x96, &[2]),
            cmd(0x02, 0x97, &[2]),
            cmd(0x02, 0xa2, &[2]),
            cmd(0x02, 0xa3, &[2]),
            cmd(0x04, 0x05, &[7]),
            cmd(0x04, 0x06, &[38]),
            cmd(0x04, 0x85, &[7]),
            cmd(0x04, 0x86, &[38]),
            cmd(0x05, 0x02, &[1]),
            cmd(0x05, 0x03, &[1]),
            cmd(0x05, 0x04, &[1]),
            cmd(0x05, 0x08, &[80]),
            cmd(0x05, 0x80, &[1]),
            cmd(0x05, 0x81, &[80]),
            cmd(0x05, 0x84, &[1]),
            cmd(0x05, 0x88, &[80]),
            cmd(0x05, 0x8a, &[1]),
            cmd(0x06, 0x03, &[2]),
            cmd(0x06, 0x08, &[6]),
            cmd(0x06, 0x09, &[80]),
            cmd(0x06, 0x0c, &[80]),
            cmd(0x06, 0x80, &[2]),
            cmd(0x06, 0x88, &[6]),
            cmd(0x06, 0x89, &[80]),
            cmd(0x06, 0x8b, &[80]),
            cmd(0x06, 0x8c, &[80]),
            cmd(0x06, 0x8e, &[14]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x12, &[1]),
            cmd(0x07, 0x13, &[3]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x07, 0x92, &[1]),
            cmd(0x07, 0x93, &[3]),
            cmd(0x0b, 0x03, &[3]),
            cmd(0x0b, 0x05, &[10]),
            cmd(0x0b, 0x0b, &[4]),
            cmd(0x0b, 0x85, &[10]),
            cmd(0x0b, 0x8b, &[4]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[44, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x00d7,
        wired_product_id: 0x00d6,
        kind: Kind::Mouse,
        name: "Razer Basilisk V3 Pro 35K Phantom Green Edition",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razermouse",
            class: "RazerBasiliskV3Pro35KPhantomGreenEditionWireless",
            event_file_regex: None,
            serial_transaction_id: 0x1f,
            onboard_lighting: false,
            key_event_link: None,
        }),
        commands: BASILISK_V3_PRO,
    },
    Device {
        product_id: 0x00db,
        wired_product_id: 0x00da,
        kind: Kind::Mouse,
        name: "Razer Cobra HyperSpeed",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0x00df,
        wired_product_id: 0x00de,
        kind: Kind::Mouse,
        name: "Razer Viper V3 Pro SE",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0x00e3,
        wired_product_id: 0x00e2,
        kind: Kind::Mouse,
        name: "Razer Basilisk V4 Pro",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0x00e8,
        wired_product_id: 0x00e7,
        kind: Kind::Mouse,
        name: "Razer Naga Pro V3",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x84, &[80]),
            cmd(0x02, 0x8c, &[10, 80]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[14]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
        ],
    },
    Device {
        product_id: 0x00ea,
        wired_product_id: 0x00eb,
        kind: Kind::Mouse,
        name: "Razer Basilisk V4 HyperSpeed",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0x025c,
        wired_product_id: 0x025a,
        kind: Kind::Keyboard,
        name: "Razer BlackWidow V3 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerBlackWidowV3ProWireless",
            event_file_regex: Some(".*Razer_Razer_BlackWidow_V3_Pro(_\\d+)?(-if01)?-event-kbd"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: Some("Razer_Razer_BlackWidow_V3_Pro-if01-event-kbd"),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x01, &[5]),
            cmd(0x03, 0x02, &[3]),
            cmd(0x03, 0x10, &[1]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x03, 0x82, &[3]),
            cmd(0x07, 0x01, &[1]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x81, &[1]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x0271,
        wired_product_id: 0x0258,
        kind: Kind::Keyboard,
        name: "Razer BlackWidow V3 Mini HyperSpeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerBlackWidowV3MiniHyperSpeedWireless",
            event_file_regex: Some(".*BlackWidow_V3_Mini_000000000000(-if01)?-event-mouse"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: Some("BlackWidow_V3_Mini_000000000000-if01-event-mouse"),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x02, &[3]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x03, 0x82, &[3]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[53, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x0290,
        wired_product_id: 0x0292,
        kind: Kind::Keyboard,
        name: "Razer DeathStalker V2 Pro",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerDeathStalkerV2ProWireless",
            event_file_regex: Some(".*DSV2_Pro_000000000000-event-kbd"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: Some("DSV2_Pro_000000000000-event-kbd"),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x02, &[3]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x03, 0x82, &[3]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x0296,
        wired_product_id: 0x0298,
        kind: Kind::Keyboard,
        name: "Razer DeathStalker V2 Pro TKL",
        tier: Tier::Tested,
        charge: ChargeDecoder::KeyboardStatus,
        first_get_delay_us: 4_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerDeathStalkerV2ProTKLWireless",
            event_file_regex: Some(".*DSV2Pro_TKL_000000000000-if01-event-mouse"),
            serial_transaction_id: 0xff,
            onboard_lighting: true,
            key_event_link: Some("DSV2Pro_TKL_000000000000-if01-event-mouse"),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x0d, &[10, 80]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x02, &[3]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x03, 0x82, &[3]),
            cmd(0x05, 0x80, &[1]),
            cmd(0x05, 0x81, &[80]),
            cmd(0x05, 0x84, &[1]),
            cmd(0x05, 0x8a, &[1]),
            cmd(0x06, 0x03, &[2]),
            cmd(0x06, 0x08, &[6]),
            cmd(0x06, 0x09, &[80]),
            cmd(0x06, 0x80, &[2]),
            cmd(0x06, 0x88, &[6]),
            cmd(0x06, 0x89, &[80]),
            cmd(0x06, 0x8b, &[80]),
            cmd(0x06, 0x8e, &[14]),
            cmd(0x07, 0x03, &[2]),
            cmd(0x07, 0x08, &[2]),
            cmd(0x07, 0x0b, &[5]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x83, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x07, 0x88, &[2]),
            cmd(0x07, 0x8b, &[5]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[56, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x80, &[80]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x02ba,
        wired_product_id: 0x02b9,
        kind: Kind::Keyboard,
        name: "Razer BlackWidow V4 Mini Hyperspeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerBlackWidowV4MiniHyperSpeedWireless",
            event_file_regex: Some(".*Razer_BlackWidow_V4_Mini_(-if01)?-event-kbd"),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: Some("Razer_BlackWidow_V4_Mini_-if01-event-kbd"),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x02, &[3]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x03, 0x82, &[3]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x02c9,
        wired_product_id: 0x02cc,
        kind: Kind::Keyboard,
        name: "Razer BlackWidow V4 Low-profile HyperSpeed",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0x02d2,
        wired_product_id: 0x02d4,
        kind: Kind::Keyboard,
        name: "Razer Blackwidow V4 Low Profile TKL",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[59]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
        ],
    },
    Device {
        product_id: 0x02d5,
        wired_product_id: 0x02d7,
        kind: Kind::Keyboard,
        name: "Razer BlackWidow V4 Tenkeyless HyperSpeed",
        tier: Tier::Checked,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: Some(OpenRazer {
            driver: "razerkbd",
            class: "RazerBlackWidowV4TenkeylessHyperSpeedWireless",
            event_file_regex: Some(
                ".*Razer_Razer_BlackWidow_V4_Tenkeyless_HyperSpeed(_\\d+)?(-if01)?-event-mouse",
            ),
            serial_transaction_id: 0xff,
            onboard_lighting: false,
            key_event_link: Some(
                "Razer_Razer_BlackWidow_V4_Tenkeyless_HyperSpeed-if01-event-mouse",
            ),
        }),
        commands: &[
            cmd(0x00, 0x04, &[2]),
            cmd(0x00, 0x40, &[2]),
            cmd(0x00, 0x81, &[2]),
            cmd(0x00, 0x82, &[22]),
            cmd(0x00, 0x84, &[2]),
            cmd(0x00, 0x86, &[2]),
            cmd(0x00, 0xc0, &[1]),
            cmd(0x02, 0x8d, &[10, 80]),
            cmd(0x02, 0x8f, &[80]),
            cmd(0x03, 0x00, &[3]),
            cmd(0x03, 0x80, &[3]),
            cmd(0x07, 0x80, &[2]),
            cmd(0x07, 0x84, &[2]),
            cmd(0x0f, 0x02, &[6, 9, 12]),
            cmd(0x0f, 0x03, &[59, 71]),
            cmd(0x0f, 0x04, &[3]),
            cmd(0x0f, 0x81, &[80]),
            cmd(0x0f, 0x84, &[3]),
        ],
    },
    Device {
        product_id: 0x02da,
        wired_product_id: 0x02cd,
        kind: Kind::Keyboard,
        name: "Razer Joro",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0xb005,
        wired_product_id: NO_CABLE,
        kind: Kind::Mouse,
        name: "Razer Viper V4 HyperSpeed",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0xb007,
        wired_product_id: NO_CABLE,
        kind: Kind::Mouse,
        name: "Razer DeathAdder V4 HyperSpeed",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
    Device {
        product_id: 0xb00b,
        wired_product_id: 0xb00a,
        kind: Kind::Mouse,
        name: "Razer Basilisk V3 Pro 35K Xbox 25 Anniversary Edition",
        tier: Tier::Listed,
        charge: ChargeDecoder::None,
        first_get_delay_us: 6_000,
        openrazer: None,
        commands: &[],
    },
];

#[must_use]
pub fn device(product_id: u16) -> Option<&'static Device> {
    DEVICES.iter().find(|d| d.product_id == product_id)
}

/// The 2.x module's first-GET wait, kept for a product the table doesn't
/// list.
pub const UNLISTED_FIRST_GET_DELAY_US: u16 = 8_000;

/// The first-GET wait the bridge starts from for this product, before it
/// learns the device's own.
#[must_use]
pub fn first_get_delay_us(product_id: u16) -> u16 {
    device(product_id).map_or(UNLISTED_FIRST_GET_DELAY_US, |d| d.first_get_delay_us)
}

impl Device {
    #[must_use]
    pub const fn support(&self) -> Support {
        match self.tier {
            Tier::Tested => Support::Tested,
            Tier::Checked => Support::Checked,
            Tier::Listed => Support::Listed,
        }
    }

    /// Whether the bridge offers a route token for this device.
    #[must_use]
    pub fn qualified(&self) -> bool {
        self.tier != Tier::Listed && !self.commands.is_empty()
    }

    /// What it can do besides what OpenRazer has, going by the writes in
    /// its list. A new model needs nothing but its commands.
    #[must_use]
    pub fn extras(&self) -> Option<Extras> {
        let has = |class, id| self.commands.iter().any(|c| (c.class, c.id) == (class, id));
        let mut settings = SETTINGS.to_vec();
        settings.retain(|(_, class, id)| has(*class, *id));
        let extras = Extras {
            settings: settings.into_iter().map(|(s, ..)| s).collect(),
            buttons: has(0x02, 0x0c) || has(0x02, 0x0d),
            macros: has(0x06, 0x09),
            profiles: if has(0x05, 0x02) { PROFILES } else { 0 },
        };
        let any = !extras.settings.is_empty() || extras.buttons || extras.macros;
        any.then_some(extras)
    }
}

/// The settings, and the write each one can't do without.
const SETTINGS: [(Setting, u8, u8); 7] = [
    (Setting::IdleDimming, 0x07, 0x0b),
    (Setting::PowerSaving, 0x07, 0x08),
    (Setting::SmartDimming, 0x07, 0x13),
    (Setting::ReelSpeed, 0x02, 0x23),
    (Setting::Acceleration, 0x02, 0x22),
    (Setting::ChargeLimit, 0x07, 0x12),
    (Setting::Tracking, 0x0b, 0x0b),
];

/// The most profiles a device keeps. The 35K says 5 (05:8a).
pub const PROFILES: u8 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandRefusal {
    /// Status, protocol type, checksum or reserved byte wrong.
    Shape,
    /// Transaction id 0 or non-zero remaining-packets bytes.
    Header,
    /// Data size 0 or bytes after the arguments not zero.
    Arguments,
    /// Class, id and size aren't in the device's list.
    NotListed,
    /// Device mode other than 0x00 (normal) or 0x03 (driver).
    DeviceMode,
    /// A button or key assignment outside the slots and layers there are.
    Assignment,
}

/// The command check a report goes through before it can reach the
/// receiver, whichever client sent it. It keeps the command surface to what
/// OpenRazer and OpenRGB actually send. Argument values are left to the
/// device firmware, except the device mode, which must stay 0 or 3, and
/// where a button or key assignment goes.
///
/// # Errors
/// Returns why the report was refused.
pub fn check_command(device: &Device, report: &Report) -> Result<(), CommandRefusal> {
    if !report::request_shape_ok(report) {
        return Err(CommandRefusal::Shape);
    }
    if report[report::TRANSACTION_ID] == 0 || report[2] != 0 || report[3] != 0 {
        return Err(CommandRefusal::Header);
    }
    let size = report[report::DATA_SIZE];
    let args_end = report::ARGS + usize::from(size);
    if size == 0 || report[args_end..report::CHECKSUM].iter().any(|b| *b != 0) {
        return Err(CommandRefusal::Arguments);
    }
    let class = report[report::CLASS];
    let id = report[report::COMMAND];
    let listed = device
        .commands
        .iter()
        .any(|c| c.class == class && c.id == id && c.sizes.contains(&size));
    if !listed {
        return Err(CommandRefusal::NotListed);
    }
    if class == 0x00 && id == 0x04 {
        let mode = report[report::ARGS];
        if !(mode == 0x00 || mode == 0x03) || report[report::ARGS + 1] != 0 {
            return Err(CommandRefusal::DeviceMode);
        }
    }
    if class == 0x02 && matches!(id, 0x0c | 0x0d) {
        // Slot, button or key, layer, function, data length, then five bytes
        // of data, which Synapse pads to 80. Slot 0 is what the device does
        // now, 1 to 5 are its own profiles.
        let args = &report[report::ARGS..args_end];
        if let [slot, control, layer, _, len, data @ ..] = args {
            let used = usize::from(*len);
            let fits = used <= 5 && data[used..].iter().all(|b| *b == 0);
            if *slot > PROFILES || *control == 0 || *layer > 1 || !fits {
                return Err(CommandRefusal::Assignment);
            }
        }
    }
    Ok(())
}

/// The receiver module of the 2.x line. 1.0 has none, and Doctor looks for
/// what is left of it.
pub const OLD_MODULE: &str = "hid-hyperflux-next";

/// Pre-release drivers that claim the same receiver. Doctor warns when DKMS
/// still has one registered, because a kernel update rebuilds it.
pub const RETIRED_DRIVERS: &[(&str, &str)] = &[
    ("hid-razer-hyperflux-v2", "0.1.0"),
    ("hid-razer-hyperflux-v2", "0.1.1"),
    ("hid-razer-hyperflux-v2", "0.1.2"),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn receiver_commands() {
        assert!((0..4).filter_map(receiver_probe).all(|r| to_receiver(&r)));
        let keyboard = pairing_kind(Some(0x0296));
        assert_eq!(
            pairing_command(true, keyboard, None)[report::TRANSACTION_ID],
            0x88
        );
        assert!(to_receiver(&pairing_command(true, Kind::Mouse, None)));
        assert!(to_receiver(&pairing_command(false, keyboard, Some(0x0296))));
        assert!(to_receiver(&unpair_command(0x00cd)));
        // Not a device the list lacks, or a lane's id.
        let listed = DEVICES.iter().find(|d| d.tier == Tier::Listed).unwrap();
        let pair = |pid| pairing_command(true, Kind::Mouse, Some(pid));
        assert!(!to_receiver(&pair(listed.product_id)));
        assert!(!to_receiver(&pair(0x1234)));
        assert!(!to_receiver(&unpair_command(listed.product_id)));
        assert!(!to_receiver(&report::build(0x1f, 0x00, 0x46, &[0x01])));
    }

    #[test]
    fn table_is_consistent() {
        for (i, d) in DEVICES.iter().enumerate() {
            assert!(
                DEVICES[i + 1..]
                    .iter()
                    .all(|o| o.product_id != d.product_id)
            );
            assert!(d.name.starts_with("Razer "), "{}", d.name);
            assert_eq!(d.qualified(), d.tier != Tier::Listed, "{}", d.name);
            // The range bench accepts. Anything shorter than 6 ms was benched.
            assert!((1_000..=8_000).contains(&d.first_get_delay_us));
            assert!(d.first_get_delay_us >= 6_000 || d.tier == Tier::Tested);
            for c in d.commands {
                assert!(!c.sizes.is_empty() && c.sizes.windows(2).all(|p| p[0] < p[1]));
                assert!(c.sizes.iter().all(|s| (1..=80).contains(s)));
            }
            if let Some(o) = &d.openrazer {
                // The serial query is how routes are checked before publishing.
                let serial = d.commands.iter().any(|c| (c.class, c.id) == (0, 0x82));
                assert!(serial, "{}", d.name);
                assert_eq!(
                    o.key_event_link.is_some(),
                    d.kind == Kind::Keyboard,
                    "{}",
                    d.name
                );
            }
        }
    }

    #[test]
    fn first_get_waits() {
        assert_eq!(first_get_delay_us(0x00cd), 3_000);
        assert_eq!(first_get_delay_us(0x0296), 4_000);
        assert_eq!(first_get_delay_us(0x02d5), 6_000);
        assert_eq!(first_get_delay_us(0x1234), UNLISTED_FIRST_GET_DELAY_US);
    }

    #[test]
    fn command_check() {
        let mouse = device(0x00cd).unwrap();
        assert_eq!(
            check_command(mouse, &report::build(0x1f, 0x07, 0x80, &[0, 0])),
            Ok(())
        );
        assert_eq!(
            check_command(mouse, &report::build(0x1f, 0x07, 0x80, &[0])),
            Err(CommandRefusal::NotListed)
        );
        assert_eq!(
            check_command(mouse, &report::build(0x00, 0x07, 0x80, &[0, 0])),
            Err(CommandRefusal::Header)
        );
        assert_eq!(
            check_command(mouse, &report::build(0x1f, 0x00, 0x04, &[0x03, 0])),
            Ok(())
        );
        assert_eq!(
            check_command(mouse, &report::build(0x1f, 0x00, 0x04, &[0x01, 0])),
            Err(CommandRefusal::DeviceMode)
        );
        let mut trailing = report::build(0x1f, 0x07, 0x80, &[0, 0]);
        trailing[20] = 1;
        trailing[report::CHECKSUM] = report::checksum(&trailing);
        assert_eq!(
            check_command(mouse, &trailing),
            Err(CommandRefusal::Arguments)
        );
        let mut bad_sum = report::build(0x1f, 0x07, 0x80, &[0, 0]);
        bad_sum[report::CHECKSUM] ^= 1;
        assert_eq!(check_command(mouse, &bad_sum), Err(CommandRefusal::Shape));
    }

    #[test]
    fn openrgb_setup_queries() {
        // OpenRGB 1.1 asks for the lighting regions and their effects while
        // it builds a controller, and the keyboard layout of every device.
        let mut regions = [0_u8; 80];
        regions[0] = 0x05;
        let mouse = device(0x00cd).unwrap();
        for (class, id, args) in [(0x0f, 0x80, &[0; 80]), (0x0f, 0x81, &regions)] {
            let query = report::build(0x1f, class, id, args);
            assert_eq!(check_command(mouse, &query), Ok(()));
        }
        let layout = report::build(0x1f, 0x00, 0x86, &[0, 0]);
        assert_eq!(check_command(mouse, &layout), Ok(()));
        let short = report::build(0x9f, 0x0f, 0x81, &[0x05]);
        assert_eq!(
            check_command(device(0x0296).unwrap(), &short),
            Err(CommandRefusal::NotListed)
        );
    }

    #[test]
    fn synapse_settings_per_model() {
        // Recorded from Synapse on these two, and passed only for them: the
        // other Basilisk V3 Pro models share the rest of the 35K's list.
        let smart_dimming = report::build(0x1f, 0x07, 0x13, &[1, 1, 1]);
        let charge_limit = report::build(0x1f, 0x07, 0x12, &[0xd0]);
        let one_height = report::build(0x1f, 0x0b, 0x0b, &[0, 4, 1, 2]);
        let two_heights = report::build(0x1f, 0x0b, 0x05, &[0, 4, 12, 11, 0, 0, 0, 0, 0, 0]);
        let dim_lighting = report::build(0x9f, 0x07, 0x0b, &[0, 1, 2, 0x58, 0x14]);
        let (mouse, keyboard) = (device(0x00cd).unwrap(), device(0x0296).unwrap());
        assert_eq!(check_command(mouse, &smart_dimming), Ok(()));
        assert_eq!(check_command(mouse, &charge_limit), Ok(()));
        assert_eq!(check_command(mouse, &one_height), Ok(()));
        assert_eq!(check_command(mouse, &two_heights), Ok(()));
        assert_eq!(check_command(keyboard, &dim_lighting), Ok(()));
        for pid in [0x00ab, 0x00d7] {
            let other = device(pid).unwrap();
            let refused = Err(CommandRefusal::NotListed);
            assert_eq!(check_command(other, &smart_dimming), refused, "{pid:04x}");
            assert_eq!(check_command(other, &two_heights), refused, "{pid:04x}");
            assert_eq!(check_command(other, &charge_limit), refused, "{pid:04x}");
        }
    }

    #[test]
    fn extras_on_the_tested_pair_only() {
        use Setting::*;
        for d in DEVICES {
            let settings = match d.product_id {
                0x00cd => vec![SmartDimming, ReelSpeed, Acceleration, ChargeLimit, Tracking],
                0x0296 => vec![IdleDimming, PowerSaving],
                _ => {
                    assert_eq!(d.extras(), None, "{}", d.name);
                    continue;
                }
            };
            let extras = Extras {
                settings,
                buttons: true,
                macros: true,
                profiles: if d.product_id == 0x00cd { 5 } else { 0 },
            };
            assert_eq!(d.extras(), Some(extras), "{}", d.name);
        }
    }

    #[test]
    fn button_and_key_assignments() {
        let (mouse, keyboard) = (device(0x00cd).unwrap(), device(0x0296).unwrap());
        // The left tilt of the wheel types A, in slot 0
        let tilt = [0, 0x34, 0, 2, 2, 0, 4, 0, 0, 0];
        let button = |args: &[u8]| check_command(mouse, &report::build(0x1f, 0x02, 0x0c, args));
        let key = |args: &[u8]| check_command(keyboard, &report::build(0x1f, 0x02, 0x0d, args));
        assert_eq!(button(&tilt), Ok(()));
        assert_eq!(key(&tilt), Ok(()));
        for (at, value) in [(0, 6), (1, 0), (2, 2), (4, 6), (9, 1)] {
            let mut wrong = tilt;
            wrong[at] = value;
            assert_eq!(button(&wrong), Err(CommandRefusal::Assignment), "{at}");
            assert_eq!(key(&wrong), Err(CommandRefusal::Assignment), "{at}");
        }
        // Synapse sends the same ten bytes padded to 80
        let mut padded = [0; 80];
        padded[..10].copy_from_slice(&tilt);
        assert_eq!(button(&padded), Ok(()));
        assert_eq!(key(&padded), Ok(()));
        for (at, value) in [(4, 6), (10, 1), (79, 1)] {
            let mut wrong = padded;
            wrong[at] = value;
            assert_eq!(button(&wrong), Err(CommandRefusal::Assignment), "{at}");
            assert_eq!(key(&wrong), Err(CommandRefusal::Assignment), "{at}");
        }
        // Each device takes only its own kind
        let refused = Err(CommandRefusal::NotListed);
        let swapped = report::build(0x1f, 0x02, 0x0d, &tilt);
        assert_eq!(check_command(mouse, &swapped), refused);
        let swapped = report::build(0x1f, 0x02, 0x0c, &tilt);
        assert_eq!(check_command(keyboard, &swapped), refused);
    }

    #[test]
    fn assignment_reads() {
        // Every mouse or keyboard we route says what its buttons or keys do.
        // Changing them stays with the tested pair.
        for d in DEVICES {
            let (list, read, write, tested) = match d.kind {
                Kind::Mouse => (0x84, 0x8c, 0x0c, 0x00cd),
                Kind::Keyboard => (0x8f, 0x8d, 0x0d, 0x0296),
            };
            let routed = d.tier != Tier::Listed;
            let ask = |id, size| check_command(d, &report::build(0x1f, 0x02, id, &[0; 80][..size]));
            let listed = |yes: bool| {
                if yes {
                    Ok(())
                } else {
                    Err(CommandRefusal::NotListed)
                }
            };
            assert_eq!(ask(list, 80), listed(routed), "{}", d.name);
            assert_eq!(ask(read, 10), listed(routed), "{}", d.name);
            let mut change = [0; 10];
            change[1] = 1;
            let change = report::build(0x1f, 0x02, write, &change);
            let yes = listed(d.product_id == tested);
            assert_eq!(check_command(d, &change), yes, "{}", d.name);
        }
    }

    #[test]
    fn macros_on_the_tested_pair_only() {
        // 06:08 gives a macro its room, which makes it. Only the 35K keeps a
        // name for one, and neither needs 06:02 first.
        let room = report::build(0x1f, 0x06, 0x08, &[0, 1, 0, 0, 0, 16]);
        let contents = report::build(0x1f, 0x06, 0x09, &[0; 80]);
        let name = report::build(0x1f, 0x06, 0x0c, &[0; 80]);
        let made_first = report::build(0x1f, 0x06, 0x02, &[0, 1]);
        let listed = |yes: bool| {
            if yes {
                Ok(())
            } else {
                Err(CommandRefusal::NotListed)
            }
        };
        for d in DEVICES {
            let pair = matches!(d.product_id, 0x00cd | 0x0296);
            assert_eq!(check_command(d, &room), listed(pair), "{}", d.name);
            assert_eq!(check_command(d, &contents), listed(pair), "{}", d.name);
            assert_eq!(
                check_command(d, &name),
                listed(d.product_id == 0x00cd),
                "{}",
                d.name
            );
            assert_eq!(check_command(d, &made_first), listed(false), "{}", d.name);
        }
    }

    #[test]
    fn profiles_per_model() {
        // The 35K's own profiles can be made, switched, named and deleted.
        // The DeathStalker's can only be read. Neither took a colour or a
        // reset on the real devices.
        let (mouse, keyboard) = (device(0x00cd).unwrap(), device(0x0296).unwrap());
        for (id, size) in [(0x80, 1), (0x81, 80), (0x84, 1), (0x8a, 1)] {
            let read = report::build(0x1f, 0x05, id, &[0; 80][..size]);
            assert_eq!(check_command(mouse, &read), Ok(()), "05:{id:02x}");
            assert_eq!(check_command(keyboard, &read), Ok(()), "05:{id:02x}");
        }
        let refused = Err(CommandRefusal::NotListed);
        for (id, size) in [(0x02, 1), (0x03, 1), (0x04, 1), (0x08, 80)] {
            let write = report::build(0x1f, 0x05, id, &[0; 80][..size]);
            assert_eq!(check_command(mouse, &write), Ok(()), "05:{id:02x}");
            assert_eq!(check_command(keyboard, &write), refused, "05:{id:02x}");
        }
        for (id, size) in [(0x0b, 1), (0x0c, 4), (0x8c, 4)] {
            let unused = report::build(0x1f, 0x05, id, &[0; 80][..size]);
            assert_eq!(check_command(mouse, &unused), refused, "05:{id:02x}");
            assert_eq!(check_command(keyboard, &unused), refused, "05:{id:02x}");
        }
    }
}
