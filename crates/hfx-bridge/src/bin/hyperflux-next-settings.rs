// SPDX-License-Identifier: GPL-2.0-only

//! hyperflux-next-settings: see `cable.rs` and docs/protocol.md.

use hfx_bridge::cable;
use hfx_proto::errors::{ErrorCode, rpc_error_with};
use hfx_proto::messages::{SettingValues, SettingsResult};
use serde_json::{Value, json};
use std::process::ExitCode;

const USAGE: &str = "Usage: hyperflux-next-settings [PRODUCT [--profile N] [--set JSON]]";

const HELP: &str = "\
Reads and changes settings a Razer device keeps itself, next to OpenRazer,
when the device is on its cable or its own dongle. On a HyperFlux V2
receiver the HyperFlux Next V2 bridge does this. Without PRODUCT it lists
the devices it can do this for. It always prints JSON.

  PRODUCT          the device's USB product id, such as 00cc
  --profile N      the profile to read and change, not the one in use
  --set JSON       settings to change first, such as '{\"reel-speed\":\"low\"}'
  --help           show this text
  --version        show the version";

struct Asked {
    product_id: u16,
    profile: Option<u8>,
    set: Option<String>,
}

fn asked(mut args: impl Iterator<Item = String>) -> Option<Asked> {
    let mut asked = Asked {
        product_id: u16::from_str_radix(&args.next()?, 16).ok()?,
        profile: None,
        set: None,
    };
    while let Some(arg) = args.next() {
        let value = args.next()?;
        match arg.as_str() {
            "--profile" if asked.profile.is_none() => asked.profile = Some(value.parse().ok()?),
            "--set" if asked.set.is_none() => asked.set = Some(value),
            _ => return None,
        }
    }
    Some(asked)
}

fn answer(asked: &Asked) -> Result<Value, Value> {
    let set = asked
        .set
        .as_deref()
        .map_or(Ok(SettingValues::default()), |s| {
            serde_json::from_str(s)
                .map_err(|e| rpc_error_with(ErrorCode::InvalidRequest, Some(&format!("({e})"))))
        });
    set.and_then(|set| cable::settings(asked.product_id, asked.profile, set))
        .map(|settings| json!(SettingsResult { settings }))
        .map_err(|error| json!({ "error": error }))
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1).peekable();
    let result = match args.peek().map(String::as_str) {
        Some(cable::GUARD) => {
            cable::stand_guard(args.skip(1));
            return ExitCode::SUCCESS;
        }
        Some("--help" | "-h") => {
            println!("{USAGE}\n\n{HELP}");
            return ExitCode::SUCCESS;
        }
        Some("--version") => {
            println!("{}", hfx_proto::PRODUCT_VERSION);
            return ExitCode::SUCCESS;
        }
        None => cable::devices()
            .map(|devices| json!({ "devices": devices }))
            .map_err(|e| {
                let error = rpc_error_with(ErrorCode::NothingSent, Some(&format!("({e})")));
                json!({ "error": error })
            }),
        Some(_) => match asked(args) {
            Some(asked) => answer(&asked),
            None => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        },
    };
    let (value, code) = match result {
        Ok(value) => (value, ExitCode::SUCCESS),
        Err(value) => (value, ExitCode::FAILURE),
    };
    println!("{value}");
    code
}
