# Hardware

HyperFlux Next V2 works with the Razer HyperFlux V2 receiver (USB
`1532:00cf`) and the keyboards and mice paired to it.

[Pairing](pairing.md) has the steps for a new one.

The bridge treats each device according to the id it has through the
receiver. A device it doesn't know is listed as `Unknown device 1532:xxxx`
and left alone.

## Devices

The status column has three values.

- tested: the device has been used through the receiver with HyperFlux
  Next V2, on my own machine or in an owner's
  [device report](#reporting-a-device). On mine that covers battery,
  charging, and lighting from OpenRazer and OpenRGB, plus Ripple on the
  keyboard.
- checked: Razer lists the device as working with the HyperFlux V2.
  OpenRazer 3.12.5 or OpenRGB 1.1 supports it, and the entry in
  `devices.toml` matches theirs. It is
  not tested through the receiver. `hyperfluxctl` and the OpenRGB page
  say `not yet tested through the receiver`.
- listed: Razer lists the device, but neither release drives it. Until
  one does, no app sends it commands for the bridge to pass on.

| Device | Kind | Through the receiver | By cable | Status | Works in |
| --- | --- | --- | --- | --- | --- |
| Basilisk V3 Pro 35K | mouse | `1532:00cd` | `1532:00cc` | tested | OpenRazer, OpenRGB |
| DeathStalker V2 Pro TKL | keyboard | `1532:0296` | `1532:0298` | tested | OpenRazer, OpenRGB |
| Naga V2 Pro | mouse | `1532:00a8` | `1532:00a7` | checked | OpenRazer, OpenRGB |
| Naga V3 Pro | mouse | `1532:00e8` | `1532:00e7` | checked | OpenRGB 1.1 |
| Basilisk V3 Pro | mouse | `1532:00ab` | `1532:00aa` | checked | OpenRazer, OpenRGB |
| Basilisk V3 Pro 35K Phantom Green Edition | mouse | `1532:00d7` | `1532:00d6` | checked | OpenRazer, OpenRGB |
| Cobra Pro | mouse | `1532:00b0` | `1532:00af` | checked | OpenRazer, OpenRGB |
| BlackWidow V3 Pro | keyboard | `1532:025c` | `1532:025a` | checked | OpenRazer, OpenRGB |
| DeathStalker V2 Pro | keyboard | `1532:0290` | `1532:0292` | checked | OpenRazer, OpenRGB |
| BlackWidow V4 Mini HyperSpeed | keyboard | `1532:02ba` | `1532:02b9` | checked | OpenRazer |
| BlackWidow V4 Low-Profile TKL HyperSpeed | keyboard | `1532:02d2` | `1532:02d4` | checked | OpenRGB |
| BlackWidow V4 Tenkeyless HyperSpeed | keyboard | `1532:02d5` | `1532:02d7` | checked | OpenRazer, OpenRGB |
| Cobra HyperSpeed | mouse | `1532:00db` | `1532:00da` | listed | |
| Basilisk V4 Pro | mouse | `1532:00e3` | `1532:00e2` | listed | |
| Basilisk V4 HyperSpeed | mouse | `1532:00ea` | `1532:00eb` | listed | |
| BlackWidow V4 Low-Profile HyperSpeed | keyboard | `1532:02c9` | `1532:02cc` | listed | |

Razer asks for the latest firmware on the mouse and the receiver before
you use them together. Razer Synapse installs it, and Synapse runs on
Windows.

In the last column, "OpenRazer" includes the apps built on it
(Polychromatic, for example). OpenRGB needs the plugin, and
[which OpenRGB loads the plugin](limitations.md#which-openrgb-loads-the-plugin)
says where it comes from. "OpenRGB 1.1" means the plugin for OpenRGB 1.1
and not Debian's, which is for 1.0.

`hyperfluxctl`, the battery widget and the apps use the upstream names.
These differ from the table: Naga Pro V3, Blackwidow V4 Low
Profile TKL, BlackWidow V4 Mini Hyperspeed and BlackWidow V4 Low-profile
HyperSpeed.

## Devices that only pair

Razer's page for the mat doesn't list the devices below, so don't expect
them to charge on it. Synapse pairs them with this receiver all the same.
HyperFlux Next V2 treats them like the devices above. None has been tested
here yet.

| Device | Kind | Through the receiver | By cable | Status | Works in |
| --- | --- | --- | --- | --- | --- |
| Viper V3 Pro | mouse | `1532:00c1` | `1532:00c0` | checked | OpenRazer |
| Viper V3 Pro SE | mouse | `1532:00df` | `1532:00de` | listed | |
| Viper V2 Pro | mouse | `1532:00a6` | `1532:00a5` | checked | OpenRazer |
| Viper Ultimate | mouse | `1532:007b` | `1532:007a` | checked | OpenRazer, OpenRGB |
| DeathAdder V4 Pro | mouse | `1532:00bf` | `1532:00be` | checked | OpenRazer |
| DeathAdder V3 Pro | mouse | `1532:00b7` | `1532:00b6` | checked | OpenRazer |
| DeathAdder V3 HyperSpeed | mouse | `1532:00c5` | `1532:00c4` | checked | OpenRazer |
| DeathAdder V2 X HyperSpeed | mouse | `1532:009c` | none | checked | OpenRazer |
| Basilisk Ultimate | mouse | `1532:0088` | `1532:0086` | checked | OpenRazer, OpenRGB |
| Basilisk X HyperSpeed | mouse | `1532:0083` | none | checked | OpenRazer |
| BlackWidow V3 Mini HyperSpeed | keyboard | `1532:0271` | `1532:0258` | checked | OpenRazer, OpenRGB |
| Viper V4 HyperSpeed | mouse | `1532:b005` | none | listed | |
| DeathAdder V4 HyperSpeed | mouse | `1532:b007` | none | listed | |
| Basilisk V3 Pro 35K Xbox 25 Anniversary Edition | mouse | `1532:b00b` | `1532:b00a` | listed | |
| Joro | keyboard | `1532:02da` | `1532:02cd` | listed | |

"None" in the cable column means a replaceable battery, or a cable id I
don't know yet. The mice without lights still get their battery, DPI and
polling rate in OpenRazer.

## The checked devices

For lighting, the bridge passes on the same commands that OpenRazer and
OpenRGB send the device through its own dongle, and it refuses commands
missing from the device's table. Lighting should therefore work in the
apps listed above. If an effect does nothing, please report it.

Apps can also ask a checked mouse or keyboard what each button or key
does. Changing that works on the tested Basilisk V3 Pro 35K and
DeathStalker V2 Pro TKL. Other models get it once an owner's report
shows their answers are the same.

The bridge asks each device for its battery level when it connects, after
resume, and every ten minutes unless the device reports it on its own.
A device that answers that it cannot tell is not asked again, and shows
`battery not reported`.

Charging comes from the same question OpenRazer asks. A mouse is asked
when you pick it up or put it down, and once a minute. A keyboard is
asked with each battery question, and when OpenRazer finds it on its
cable or loses it there. Like OpenRazer, the bridge counts any answer
other than 0 as charging. On its mat, for example, the Basilisk V3 Pro
35K answers 6. Some devices say they cannot tell, or give an answer too
short to hold a value. The bridge stops asking those until they pair
again. `hyperfluxctl` and the OpenRGB page then say
`charging not reported` for them.

The Naga V3 Pro and the BlackWidow V4 Low-Profile TKL HyperSpeed get both
questions too, even though neither OpenRazer 3.12.5 nor OpenRGB 1.1 reads
the battery of either one. Owners' captures and open OpenRazer pull requests
show both answering the battery question on their own dongles. The same
captures show them answering the charging question, with 1 on their cables.

Only the Basilisk V3 Pro 35K says whether it's on its mat.

Without a charging state, the desktop's battery widget shows a device as
discharging ([limitations](limitations.md#batteries) says why). OpenRazer
apps may still say charging, since they ask the device themselves.

Ripple on a keyboard needs its key presses on the receiver's keyboard
node. The DeathStalker V2 Pro TKL delivers them there.

Not tested on any checked device:

- the answers to the battery and charging questions through the receiver
- lighting through the receiver
- Ripple on the checked keyboards

## Receivers

Testing uses one receiver. Several at once work in the simulator.

Not tested: two or more receivers on real hardware.

## A device plugged in by cable

By cable a device has its wired id, the one in the table above. While a
wired device with that id is bound to its OpenRazer driver, the bridge takes
away the copy it made for OpenRazer through the receiver, and OpenRazer and
Polychromatic then list the device once, as the wired one. The bridge does
this as soon as the kernel announces the wired device, before openrazer-daemon
picks it up. It makes the copy again when the cable comes out. In the meantime
`hyperfluxctl devices` says `openrazer: on its cable`. The battery entry
stays, and the other device on the receiver is unaffected.

When does a device count as wired? The Basilisk V3 Pro 35K became a wired
mouse as soon as its cable went in. With the DeathStalker V2 Pro TKL it
depends on the switch. On 2.4 GHz with the cable in, it charges and stays
on the receiver, with no wired copy, and nothing changes. With the switch
off and the cable in, it's a wired keyboard, and the bridge steps aside.

The bridge tells a second unit apart by its serial. OpenRazer lets only its
own group read the serial itself, but the patched drivers also publish a
world-readable `serial_sha256` (a hash of the serial), which the bridge can
read. If the hash on the cable differs from the paired device's, it is
another unit and the copy stays. If it matches, it is the paired device on
its cable, and the copy goes.

The bridge has no say over a wired device. A
[package of its own](without-the-receiver.md) changes its settings there.

Without a hash to compare (an older driver that lacks the attribute, or an
unreadable serial), the bridge goes by the wired id alone, and a second
unit's cable then hides the paired device's copy while it is plugged in.

The hash is not the serial, so the attribute doesn't give the serial
away. Still, it is no real secret
([privacy](privacy.md#who-on-the-computer-can-see-what) says why). It
keeps the serial out of plain sight and nothing more.

## Reporting a device

If you own a checked device, a report turns it into a tested one. Run

    hyperfluxctl report

and follow what it prints. It takes about three minutes. You'll be asked
to:

- leave the device alone
- use it
- put a mouse on and off the HyperFlux V2 mat
- plug the cable in and out
- let the device sleep and wake

The result is one `hyperflux-next-report-*.json` file. It holds the output
of `devices`, `doctor`, `probe receiver` and `bench --defaults`, the guided
capture, what each button or key does now, and the lines of this boot's
bridge and keeper logs about OpenRazer, refused commands, serials and the
cable. Key presses and pointer movement are not recorded. There are no
serial numbers in it either, and
[privacy](privacy.md#files-for-bug-reports) lists what else it leaves out.

An app that keeps drawing lighting on a device holds it the whole time,
and the report then leaves that device's buttons or keys out. Its last
lines name the device. Stop the effect and run the report again.

Then post a
[device report](https://github.com/hyperflux-next/hyperflux-next-v2/discussions/new?category=device-reports),
attach the file, give the device's name and tick what you saw work. Reports
live in Discussions, where other owners of the same device can add theirs.
