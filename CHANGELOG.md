# Changelog

Each section is also the release's notes on GitHub.

## 1.1.0

Reboot after updating Full: its OpenRazer driver changes, and Doctor
reports HFX-401 until you do. On Core, a restart of the bridge and keeper
is enough. Doctor reports HFX-214 until the new bridge runs.

### Added

- Apps can read and change the tested mouse's and keyboard's own settings
  by name, and the lights go on meanwhile.
- The Basilisk V3 Pro 35K's tracking distance is one of them.
- The bridge tells apps which of these settings a device has.
- A new package, `hyperflux-next-v2-settings`, does the same for these two
  devices on a cable or their own dongle. It needs no receiver.
- Apps can change what the 35K's buttons and the DeathStalker V2 Pro TKL's
  keys do.
- The 35K's own profiles can be made, switched, named and deleted. The
  DeathStalker's can be read.
- Macros can be stored on both.
- Apps can ask the other checked mice and keyboards what each button or
  key does.
- `hyperfluxctl report` includes what each button or key does.
- `hyperfluxctl pair` finds, pairs and unpairs a mouse or a keyboard, so
  the tested and checked devices no longer need Synapse for that.
- Six codes, HFX-113 to HFX-118, say why pairing didn't start or finish.
- The guide has a page on pairing.
- HFX-401 has a way to load the new drivers without a reboot.

### Changed

- The OpenRazer driver prints a repeated warning at most ten times in five
  seconds.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.9

Reboot after updating Full. The OpenRazer driver changes, and Doctor
reports HFX-401 until the reboot. Core needs no reboot, but the new bridge
runs only after a restart, and until then Doctor reports HFX-214.

On Fedora, Full 1.0.8 installed over OpenRazer's own driver package left
no driver. Updating to 1.0.9 and rebooting brings it back.

### Added

- 15 more devices that Synapse pairs with the receiver. OpenRazer drives
  ten of them.
- Doctor says when no receiver is attached or nothing is paired.
- Doctor names a device that isn't supported yet, and a bridge older than
  its package.
- `install.sh` says when the kernel has no headers for the OpenRazer
  driver.
- Each Ubuntu and Debian release has a repository file of its own.

### Changed

- On Debian, Full recommends the OpenRGB plugin, so a new OpenRGB can't
  keep Full out.
- `hyperfluxctl support-bundle --preview` prints the bundle itself.
- The removal guide gives OpenRazer its own driver back when Full goes.

### Fixed

- Plugging in a wired keyboard could crash the kernel when the same model
  was paired.
- A mouse that woke for a second or two could stop openrazer-daemon adding
  devices.
- OpenRGB could crash on quit while something drew.
- OpenRGB profiles never reached the receiver's devices.
- A device asleep when OpenRGB started got a broken entry.
- A colour OpenRGB sent while OpenRazer had the device was lost.
- Doctor said ready without a receiver, or with OpenRazer's drivers not
  loaded.
- A device the bridge doesn't know hid the other device on the receiver.
- A sleeping keyboard could show as online for as long as it slept.
- Batteries and charging stood still while an app drew without a pause.
- The keyboard's requests got slower after every quiet minute.
- A replugged receiver could be missed when it got its old hidraw numbers.
- `hyperfluxctl report` lost the capture when no device could be measured.
- `hyperfluxctl watch` kept running after the program reading it quit.
- The Python SDK took a reply in two pieces for a closed connection.
- On Aeon and Kalpa, `install.sh` dropped an update waiting for the next
  boot.
- On Debian and Ubuntu, systemd didn't see Core's updated services until
  a reload.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.8

Reboot after updating Full. The OpenRazer driver moves to 3.12.5, and the
old one stays loaded until the reboot, so Doctor reports HFX-401 until
then. Core has no driver and needs no reboot.

### Added

- The bridge and Doctor work with OpenRazer's own driver once it takes
  virtual devices.
- When that driver shows a device's battery, the bridge stops showing its
  own.

### Changed

- The OpenRazer driver is 3.12.5, with the same HyperFlux Next V2 patches.
- Debian's and Ubuntu's openrazer-daemon 3.12.4 still installs next to it.

### Fixed

- install.sh on Fedora Atomic and Bazzite waits for a system update that
  is running.
- With an update waiting for a reboot, install.sh layers Core onto it and
  says to run it again after the reboot.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.7

Reboot after updating. This release changes the OpenRazer driver, and the
old one stays loaded until you do. Meanwhile Doctor reports HFX-401.

Fedora and openSUSE get openrazer-daemon 3.12.5 from OpenRazer now. It's
the 3.12.4 daemon with a new version number, and it works with this
release's driver.

### Fixed

- Unplugging a wired keyboard or mouse could leave it half removed until
  a reboot.
- A half-removed wired device kept the same device on the receiver away
  from OpenRazer apps.
- razerkbd and razermouse logged every request to a device that was
  already gone.
- Doctor said ready when OpenRazer was missing a device on its cable.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.6

On Fedora and openSUSE, Doctor reports HFX-401 after the update until the
next boot, which installs the rebuilt driver. The devices keep working
meanwhile.

### Added

- Doctor's HFX-401 names the kernel the driver was built for, and what to
  do about it.
- The package site has an icon, a sitemap and link previews.

### Changed

- A keyboard or mouse waking from sleep reaches OpenRazer apps sooner
  (0.36 s down to under 20 ms on the TKL).
- The openSUSE guide asks Tumbleweed users to run `zypper dup` before
  installing.

### Fixed

- The bridge logged "another client holds the device" for its own battery
  query.
- The package site's text jumped when its font arrived on phones.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.5

Reboot after updating. This release changes the OpenRazer driver, and the
old one stays loaded until you do. Meanwhile Doctor reports HFX-401.

### Added

- Apps can change the DeathStalker V2 Pro TKL's power saving and idle
  dimming, as Synapse does.
- The Basilisk V3 Pro 35K's Smart Dimming, scroll settings and charge
  limit are open too.
- The package site has a front page with the install line, the guides
  and the devices.

### Fixed

- After a DeathStalker V2 Pro TKL Fn lighting shortcut, OpenRazer's
  changes didn't show.
- On a shared receiver, a keyboard request right after the mouse's answer
  could get lost.
- While an app drew lighting, the mouse's charging state could go minutes
  without an update.
- razerkbd and razermouse logged the bridge's error replies as "Invalid
  Report Length".

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.4

Fedora 45 came out two days before 1.0.3, and the site had no packages
for it. Coming from 1.0.2 or older on Fedora or openSUSE, reboot after
updating: updates don't restart the services.

### Added

- Packages for Fedora 45, next to Fedora 44 until its end of life.
- `install.sh` reads the site's list of releases, and a new release needs
  no new script.
- `hyperfluxctl doctor --fix` restarts `openrazer-daemon` once it stops
  listing the devices.

### Changed

- Doctor's HFX-404 says which of its four causes it found, and what to
  do.
- Fedora's repository file lets dnf carry on when the site lacks a
  release.
- The Debian plugin package requires the OpenRGB 1.0 series it was built
  for.
- Release files are named by release, such as `fedora-45-` or
  `ubuntu-26.10-`.

### Fixed

- After upgrading to Fedora 45, dnf skipped the site and got no updates
  ([#11](https://github.com/hyperflux-next/hyperflux-next-v2/issues/11)).
- On image-based Fedora 45, such as Bazzite, Core couldn't be layered or
  updated.
- `install.sh` needed `awk`, which minimal images such as Tumbleweed's
  container lack.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.3

With SELinux enforcing, as on Fedora and new Tumbleweed installs, the
bridge couldn't open the receiver and nothing worked. On Fedora and
openSUSE, reboot after updating: updates don't restart the services.

### Added

- `install.sh` layers Core on image-based Fedora and openSUSE, such as
  Bazzite or Aeon ([how](docs/user/install-rpm.md#image-based-systems)).

### Changed

- Updates on Fedora and openSUSE rebuild the OpenRazer drivers, which are
  unchanged since 1.0.0.

### Fixed

- On Fedora and openSUSE, the bridge and keeper run from
  `/usr/libexec/hyperflux-next`, unconfined by SELinux
  ([#11](https://github.com/hyperflux-next/hyperflux-next-v2/issues/11)).
- The proxy behind your socket is now `hyperflux-next-proxy`. Tumbleweed's
  SELinux blocked `systemd-socket-proxyd`.
- Full can be installed on openSUSE: rpm no longer asks the kernel for
  DKMS-built drivers.
- On Debian and openSUSE, Doctor reported HFX-401 with the drivers loaded:
  it couldn't find `modinfo`.
- On openSUSE's `kernel-default-base`, installing Core pulled in a second
  kernel.
- After a bridge stop and start, your socket stayed closed until the next
  login.
- Removing Core on Debian, Fedora or openSUSE left each login's socket
  enabled.
- Doctor reports HFX-209 when SELinux runs a service as `init_t`.
- Doctor said ready while the keeper couldn't open `/dev/uhid`. HFX-408
  says why now.
- On a kernel without uhid, HFX-408 names the kernel to install.
- Doctor reported a running but silent bridge as stopped. It reports
  HFX-210 now.
- Just after the bridge started, Doctor could report HFX-208 while the
  keeper was still reconnecting.
- A stalled download in `install.sh` now times out after 20 seconds and is
  retried three times.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.2

`install.sh` now runs on distributions based on a supported release,
which it used to refuse. In the packages, one log message changed, and
the man page names the right version.

### Fixed

- `install.sh` reads `ID_LIKE` from `/etc/os-release`, so a distribution
  based on a supported release gets that release's packages.
- On a distribution based on another Ubuntu release, `install.sh` says
  which one and stops.
- On Arch and the distributions based on it, Full now gets the headers for
  each installed kernel that has a headers package in the repositories,
  such as `linux-cachyos` or `linux-rt`. It used to look only for `linux`,
  `linux-lts`, `linux-zen` and `linux-hardened`.
- `install.sh` stops before changing anything on an image-based
  distribution with a read-only `/usr`, such as Bazzite or SteamOS.
- It also stops on a distribution that boots another init, such as Artix,
  since the bridge is a systemd service.
- On Arch, a package list left over from 2.x (signed with the old key)
  broke the kernel header lookup, then stopped pacman. `install.sh` now
  deletes that list first, and
  [moving from 2.x](docs/user/moving-from-2x.md) tells you to delete it
  too.
- If pacman or zypper still uses the 2.x repository, `install.sh` stops and
  links to [moving from 2.x](docs/user/moving-from-2x.md).
- On Arch, gpg's notes about its trust database now show only if adding or
  signing the key fails.
- On openSUSE with Full, `install.sh` now enables `dkms.service`, which
  openSUSE ships turned off. Without it the OpenRazer drivers were built
  but never installed.
- In [moving from 2.x](docs/user/moving-from-2x.md), the commands for
  installing the release files now match the files' names.
- When the other end of a socket runs as the wrong account, the bridge and
  the device keeper say so without printing user ids.
- `man hyperfluxctl` said 1.0.0 in 1.0.1. `scripts/set-version` now
  updates the man page and the bug report form too. Tests check them, and
  the versions, releases, fingerprints and timings the docs quote.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.1

Nothing in the packages changed. This release adds a way to install them
with one line.

### Added

- `install.sh` on the package site, which runs steps 1 to 3 of the install
  guide for your distribution:

  ```sh
  curl -fsSL https://hyperflux-next.github.io/hyperflux-next-v2/install.sh | sh
  ```

  The key it downloads has to match the hash written in the script, or it
  stops before changing anything. Your package manager still lists what
  it will install and asks first. For Core, end the line with
  `sh -s -- --core`.

### Signing key

Same key as 1.0.0:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`

## 1.0.0

HyperFlux Next V2 starts its own version numbers, error codes and client
protocol.

The packages have new names and replace the `hyperflux-next-*` packages of
2.x. The package repository has a new address as well, and
[moving from 2.x](docs/user/moving-from-2x.md) explains the switch.

There are packages for Arch Linux, Ubuntu 26.10, Debian 14, Fedora 44 and
openSUSE Tumbleweed, all for x86_64:

- `hyperflux-next-v2-linux` (Core)
- `hyperflux-next-v2-openrazer-driver-dkms`
- `hyperflux-next-v2-full` (Full)
- `hyperflux-next-v2-openrgb-plugin`, everywhere but openSUSE

### Changed

- Drop the receiver kernel module. Core needs no kernel headers and no
  Secure Boot key.
- The bridge reaches the receiver through hidraw, and batteries show
  through `/dev/uhid`.
- Core replaces `hyperflux-next-dkms`, and switching removes the 2.x
  module.
- Replace the root relay with two unprivileged services, each with a user
  of its own:
  - the bridge talks to the receiver and the apps
  - the device keeper, a small service the bridge starts, reads the
    receiver's input and holds the battery entries and the virtual
    devices OpenRazer drives
- Key presses never leave the keeper. The bridge learns only that a key
  was used, and a fault in the app-facing bridge can't expose what was
  typed or create input devices.
- Neither service polls. Each sleeps until the receiver, an app or a timer
  needs it.
- Both sandboxes allow no IP traffic, no view of other processes and no
  privileged system calls.
- Shorter waits for answers, down from 8 ms for the first read and 10 ms
  for the next:
  - first read 3 ms after sending to the Basilisk V3 Pro 35K
  - 4 ms for the DeathStalker V2 Pro TKL, 6 ms for the other supported
    devices
  - the next read after 1 ms
  - a busy answer no longer ends the exchange: the bridge reads on until
    the real one comes
  - on the mouse, a query takes about 4.2 ms in `hyperfluxctl bench` (was
    9.4 ms)
  - on the keyboard, about 5.2 ms (was 9.3 ms)
- Learn each device's own wait from these values, between 2 and 8 ms, show
  it in `hyperfluxctl devices` and keep it in `/var/lib/hyperflux-next` for
  the next start, while device and firmware stay the same.
- Ask every tested and checked device for its battery when the bridge
  starts and after resume, and again after ten minutes without a reading.
- A device that answers that it cannot tell is not asked again until it
  pairs again.
- Ask a mouse whether it is charging when it is picked up or put down:
  - needed because the receiver does not report the mat
  - the keeper tells the bridge when the mouse moves
  - on the Basilisk V3 Pro 35K, charging cleared about four seconds after
    a lift
  - charging came back at once on the mat
  - checked mice get the same checks (not confirmed through the receiver)
- Ask every checked device whether it charges (not confirmed through the
  receiver).
- Only the Basilisk V3 Pro 35K says whether it is on its mat.
- Keep an old battery reading in the widget, with its age, instead of
  dropping it.
- No low-battery warning in `hyperfluxctl battery --waybar` or on the
  OpenRGB page while the level rises.
- Step aside for a device that is plugged in by cable:
  - watch for a wired device with the model's cable id bound to its
    OpenRazer driver
  - while it is bound, remove the OpenRazer copy made through the receiver
  - remove it as soon as the kernel announces the wired device, before
    OpenRazer's daemon gets to it
  - make the copy again when the cable goes
  - tell a second unit apart by the serial hash the patched drivers publish
  - go by the id alone when there is no hash
  - stop asking the receiver for the serial number while the cable is in
- A device with no usable serial number still reaches OpenRazer.
- Ask the receiver which devices it has paired, the way other Razer
  receivers are asked:
  - without an answer, read its list of paired devices by the marker
    before their product ids
  - unlike the list, the answer keeps a mouse's id while it is on its
    cable
  - `hyperfluxctl devices` says which of the two named the devices
  - if neither did, a battery shows as an unidentified pointer or keyboard
    device until the receiver names it
- Log a failed OpenRazer device once per reason and delay, not at every
  retry.
- Offer apps all twelve devices that OpenRazer or OpenRGB support.
- The ten not tested through the receiver are labelled
  `not yet tested through the receiver`.
- Use `plugdev` as the OpenRazer group on Ubuntu, Debian, Fedora and
  openSUSE, as their OpenRazer expects. Arch uses `openrazer`.
- The client protocol is now version 1, and apps written for the 2.x
  protocol need an update.
- The OpenRGB plugin comes updated.
- The patched OpenRazer drivers build on Linux 6.1, 6.6, 6.12 and the latest
  release.
- The OpenRGB plugin has a package of its own:
  - built for OpenRGB 1.1 with Qt 6 and for OpenRGB 1.0 with Qt 5
  - Full brings it on Arch and Debian, whose own OpenRGB loads it
  - on Ubuntu and Fedora it is built for OpenRGB 1.1 from openrgb.org,
    which you install first
  - openSUSE has no OpenRGB that can load it

### Added

- Three support levels:
  - tested devices have been used through the receiver
  - checked devices are on Razer's list for the HyperFlux V2 and driven by
    OpenRazer 3.12.4 or OpenRGB 1.1, with device table entries that match
    theirs
  - listed devices are on Razer's list, but nothing drives them yet
- The Basilisk V3 Pro 35K Phantom Green Edition, as a checked device.
- The Naga V3 Pro, as a checked device in the OpenRGB 1.1 plugin only,
  since OpenRGB 1.0 (which Debian's plugin is for) and OpenRazer 3.12.4 do
  not know it.
- The Naga V2 Pro in OpenRazer and Polychromatic, and its battery level.
- OpenRazer reads the poll rate of the Basilisk V3 Pro, the Basilisk V3 Pro
  35K, the Cobra Pro and the BlackWidow V4 Tenkeyless HyperSpeed.
- Several receivers at once, each with its own key-press links for Ripple.
  So far this has run in the simulator and nowhere else.
- Presence `asleep`, for devices that answer that they are sleeping.
- "charging not reported" and "battery not reported", for a device that
  cannot tell the bridge:
  - shown in `hyperfluxctl` and on the OpenRGB page
  - the desktop's battery widget shows such a device as discharging,
    because that is all the kernel offers
- `hyperfluxctl devices` shows:
  - whether the receiver has a device connected right now
  - what became of its OpenRazer device: live, on its cable, or why not
  - counts of each device's exchanges since the bridge started, which show
    when a device needs other timings
- New `hyperfluxctl` commands: `battery` (with `--waybar`), `watch`,
  `bench`, `capture`, `stall-check` and `report`.
- `--json` on every command, `doctor --fix`, shell completions and a man
  page.
- `hyperfluxctl report` makes one file for a device-support request:
  - the devices output, a guided capture it prompts you through and a
    bench run
  - Doctor, the receiver probe, and this boot's logs from the bridge and
    the device keeper
  - no serial numbers, and receiver ids masked
- The device report form asks for the report file and the device's name.
- `capture` records the receiver's reports to help add a device, and
  leaves out key presses, receiver ids and the parts of the paired-device
  list that could tell receivers apart.
- `bench` measures every online device and counts busy, failed, no-response
  and unsupported answers apart.
- `bench --retry-us` tries other waits between reads, and
  `bench --defaults` measures at the bridge's own timings.
- `stall-check` looks for moments when the cursor freezes while the mouse
  moves.
- `stall-check` lists what HyperFlux Next V2 and the kernel were doing at
  that moment.
- `stall-check --ab` compares half a minute with battery queries and half
  without.
- New Doctor checks:
  - HFX-204 (this login can't reach the bridge)
  - HFX-205 (the desktop doesn't show a battery the bridge has)
  - HFX-206 (the bridge can't work out the receiver's paired devices)
  - HFX-207 (the bridge couldn't create a device's OpenRazer device).
    HFX-404 leaves such devices out.
  - HFX-208 (the device keeper is not running, or the bridge does not
    have it)
  - HFX-304 (Secure Boot blocks the OpenRazer drivers)
  - HFX-305 (DKMS records of an old driver that cannot load anything)
  - HFX-408 (`/dev/uhid` is not usable)
  - HFX-409 (another user can write `/dev/uhid`)
  - HFX-410 (your login can open the receiver's LampArray interfaces,
    which OpenRGB would list as a second copy of each device)
- A world-readable `serial_sha256` on the patched razerkbd and razermouse,
  the hash of a device's serial.
- With `serial_sha256` the bridge tells the paired device on its cable from
  a second unit of the model, and it never reads the serial for this.

### Security

- The shipped OpenRazer drivers now check `hid_is_usb()` before treating a
  device as USB, and a crafted `/dev/uhid` device with a Razer id can't
  make them read a non-USB device as one.
- The fix is a patch of its own, which OpenRazer can take as it is.

### Removed

- The root relay and its preflight service.
- The configuration file.
- Lighting restore.
- The `qualification` command, which `capture` replaces.

### Signing key

The packages and the repository are signed with a new project key. Check
that the key you downloaded has these fingerprints:

- primary: `2068 74CA DD1B 64B3 2483  E2A8 5FC5 921D E97A F7AA`
- signing subkey: `69F3 5BC0 4765 FB65 A86C  D4C9 3E3C 3891 CB26 21D9`
