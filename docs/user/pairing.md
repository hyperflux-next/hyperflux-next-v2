# Pairing

The HyperFlux V2 has a slot for a mouse and one for a keyboard. Either can
stay empty. What you paired in Synapse on Windows works here too: the list
is in the receiver, not on the computer.

`hyperfluxctl` can pair the devices marked tested or checked on the
[hardware page](hardware.md). For the listed ones you still need Synapse.

## Before you start

- Close OpenRGB and Polychromatic. Pairing won't start while an app
  controls the mouse or the keyboard.
- Set the device to 2.4 GHz, not Bluetooth.
- Take it off its cable and unplug its own dongle.
- Keep it close to the receiver.

The other device may drop for a moment while the receiver looks or pairs.
It comes back by itself.

## Pair a mouse

Lay the mouse on the receiver, switch it on and move it a little: a
sleeping mouse is not found. Then run:

```sh
hyperfluxctl pair look mouse
```

This took 10 seconds with my Basilisk V3 Pro 35K. The last line names the
mouse and has the command that pairs it:

```text
Found Razer Basilisk V3 Pro 35K. Pair it with: hyperfluxctl pair 00cd
```

Run that command. When it says `paired`, move the mouse and check that
`hyperfluxctl devices` lists it.

## Pair a keyboard

Press one of the keyboard's keys again and again, about twice a second,
while the receiver looks. Shift is a good one, it types nothing. Don't just
hold it: mine slept through three looks that way, and tapping Shift got it
found on the first one.

```sh
hyperfluxctl pair look keyboard
```

Then run the command from the last line and press the key a few more times.

With only one keyboard you cannot type once its cable is off. Enter both
steps while the cable is still in, with your keyboard's id at the end (the
[hardware page](hardware.md) has it, `0296` is the DeathStalker V2 Pro
TKL):

```sh
sleep 15; hyperfluxctl pair look keyboard && hyperfluxctl pair 0296
```

You then have 15 seconds to pull the cable, set the switch to 2.4 GHz and
start tapping Shift.

On mine that line took 25 seconds. After a look without a pair, a keyboard
that was connected can stay dark. Press a key and it comes back.

## Unpair a device

`hyperfluxctl devices` shows the id. For the DeathStalker:

```sh
hyperfluxctl pair unpair 0296
```

The keyboard goes dark and stops typing until you pair it again or plug in
its cable, and `hyperfluxctl devices` stops listing it. To put another
mouse or keyboard in a slot, unpair the old one first. I have not tried
pairing one into a slot that is taken.

## If it fails

| Code | What happened |
| --- | --- |
| [HFX-113](troubleshooting.md#hfx-113) | the receiver is still busy with another look or pair |
| [HFX-114](troubleshooting.md#hfx-114) | an app controls the mouse or keyboard |
| [HFX-115](troubleshooting.md#hfx-115) | `hyperfluxctl` cannot pair this model yet |
| [HFX-116](troubleshooting.md#hfx-116) | the receiver found nothing |
| [HFX-117](troubleshooting.md#hfx-117) | the device never answered |
| [HFX-118](troubleshooting.md#hfx-118) | the receiver turned the command down |

Ctrl+C stops a look or a pair, and so does `hyperfluxctl pair stop` from
another terminal.

## What has been tried

I have paired two devices this way, the Basilisk V3 Pro 35K and the
DeathStalker V2 Pro TKL. Both could be found and paired again while the
receiver still had them on its list. Both also came back after
being unpaired. The checked devices get the same commands with their own
id. If you pair one of them, please
[tell me how it went](hardware.md#reporting-a-device).
