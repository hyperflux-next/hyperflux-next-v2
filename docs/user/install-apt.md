# Install on Ubuntu or Debian

This guide covers Ubuntu 26.10 (stonking), Debian 14 (forky) and
distributions based on them. On Debian, apt adds the OpenRGB plugin to Full,
for Debian's own OpenRGB 1.0. Ubuntu's plugin works with OpenRGB 1.1 from
openrgb.org: see [the OpenRGB page](#the-openrgb-page).

Older releases aren't supported. Ubuntu 26.04 LTS and Debian 13 package
OpenRazer versions that lack some of the supported keyboards, and Debian
13 doesn't package OpenRGB. Anything based on an Ubuntu LTS release, such
as Linux Mint or Pop!_OS, isn't supported either. Debian 14 is still
Debian's testing release, and its own packages change more often than in
a stable release.

You need x86_64, the HyperFlux receiver plugged in with your keyboard and
mouse paired to it, and an account that can use `sudo`. Keep the
receiver, keyboard and mouse connected the whole time.

If you'd rather not type the steps below, this does 1 to 3 in one go:

```sh
curl -fsSL https://hyperflux-next.github.io/hyperflux-next-v2/install.sh | sh
```

With Full it also installs `linux-headers-generic` on Ubuntu or
`linux-headers-amd64` on Debian. apt lists the packages and asks before
installing them. If your kernel ends up without headers, the script says so
at the end, and step 2 has the reason. The optional OpenRGB plugin for
Ubuntu is left to you ([the OpenRGB page](#the-openrgb-page)). For Core, end
the line with `sh -s -- --core`.

## 1. Add the repository

You do this once. The project runs this repository itself. Its package
lists are signed with the project signing key, and apt rejects them
without it.

```sh
sudo install -d -m 0755 /etc/apt/keyrings
sudo curl --proto '=https' --tlsv1.2 -fL -o /etc/apt/keyrings/hyperflux-next.asc \
  https://hyperflux-next.github.io/hyperflux-next-v2/hyperflux-next-repository-key.asc
gpg --show-keys --with-subkey-fingerprints /etc/apt/keyrings/hyperflux-next.asc
```

Compare the fingerprints with the ones in the notes of the
[latest release](https://github.com/hyperflux-next/hyperflux-next-v2/releases/latest).
If they differ, stop and remove the file with
`sudo rm /etc/apt/keyrings/hyperflux-next.asc`.

Then add the repository. Each release has a file of its own, named after its
codename. For Ubuntu 26.10:

```sh
sudo curl --proto '=https' --tlsv1.2 -fL -o /etc/apt/sources.list.d/hyperflux-next.sources \
  https://hyperflux-next.github.io/hyperflux-next-v2/ubuntu/stonking.sources
```

On Debian 14 the address ends in `/debian/forky.sources` instead. Ubuntu's
file looks like this:

```text
Types: deb
URIs: https://hyperflux-next.github.io/hyperflux-next-v2/ubuntu
Suites: stonking
Components: main
Architectures: amd64
Signed-By: /etc/apt/keyrings/hyperflux-next.asc
```

## 2. Install

Full makes the devices work in OpenRazer apps such as Polychromatic, and
on Debian in OpenRGB too. It brings Core with it. Core is just the
bridge, its device keeper and `hyperfluxctl`. With Core alone, batteries
show on the desktop but lighting apps can't reach the devices. If you
aren't sure, take Full.

Full builds OpenRazer's kernel drivers with DKMS, which needs your
kernel's headers. `linux-headers-generic` on Ubuntu and
`linux-headers-amd64` on Debian follow the standard kernels. Core needs
none.

On Debian, update the whole system first with `sudo apt full-upgrade`, and
reboot if that brought a new kernel. Debian 14 keeps headers for its newest
kernel alone. If yours is older, the driver is built for a kernel you don't
have, and Doctor reports [HFX-401](troubleshooting.md#hfx-401).

```sh
sudo apt update
sudo apt install hyperflux-next-v2-full linux-headers-generic   # Debian: linux-headers-amd64
```

For Core, install `hyperflux-next-v2-linux` instead.

If your distribution's `openrazer-driver-dkms` is installed, apt
replaces it. Full brings its own build of the same driver, and the stock
`openrazer-daemon` works with it.

## 3. Enable and reboot

Installing starts nothing. With Full and Secure Boot on, first enrol the
DKMS key, as [Secure Boot](secure-boot.md) shows. Until you do, the
OpenRazer drivers will not load. Then enable the bridge and your own
socket, and reboot:

```sh
sudo systemctl enable hyperflux-next-bridge.service "hyperflux-next-client@$(id -u).socket"
sudo reboot
```

Other desktop users each need their own
`hyperflux-next-client@UID.socket`.

## 4. Check

After you log in again, run `hyperfluxctl doctor`. On Debian with Full
it prints:

```text
HyperFlux Next V2 is ready.
Driver active, bridge running, 1 receiver.
No action required.
```

On Ubuntu, Full adds `Optional OpenRGB plugin is not installed.` until
you set up [the OpenRGB page](#the-openrgb-page). Core adds
`Optional Full integration is not installed.` Both are expected. For
anything else, do what Doctor's `Do:` line says, or look up its code in
[troubleshooting](troubleshooting.md).

## Apps

The apps are separate projects with their own packages:

```sh
sudo apt install openrazer-daemon python3-openrazer   # Ubuntu and Debian
sudo apt install openrgb                             # Debian only
sudo gpasswd -a "$USER" plugdev
```

OpenRazer talks to members of `plugdev` and nobody else, so log out and
back in after joining. Polychromatic is not packaged in Ubuntu 26.10 or
Debian 14. [Its website](https://polychromatic.app) lists other ways to
install it. Then see [first run](first-run.md).

## The OpenRGB page

The plugin shows the devices in OpenRGB and adds a HyperFlux Next V2 page
with their batteries. Nothing else needs it.

On Debian, apt installs the plugin along with Full, and Debian's own
`openrgb` with the plugin. Keep that `openrgb`. The plugin is built for
OpenRGB 1.0, and the 1.1 package from openrgb.org does not load it. If you
don't want either, `sudo apt remove hyperflux-next-v2-openrgb-plugin openrgb`
leaves Full as it is.

Ubuntu's own OpenRGB is too old for the plugin. Get OpenRGB 1.1 from
[openrgb.org](https://openrgb.org/releases.html) instead. You need the
Debian Trixie package for x86_64, `openrgb_1.1_amd64_trixie_8e16de2.deb`,
and the two Trixie hidapi-hotplug packages that the page links to:

- `libhidapi-hotplug-hidraw0_0.15.0-1_trixie_amd64.deb`
- `libhidapi-hotplug-libusb0_0.15.0-1_trixie_amd64.deb`

The Bookworm package fails to install on Ubuntu 26.10. In the folder you
saved the files to, run:

```sh
sudo apt install ./libhidapi-hotplug-*_trixie_amd64.deb ./openrgb_1.1_amd64_trixie_8e16de2.deb
sudo apt install hyperflux-next-v2-openrgb-plugin
```

If OpenRGB 1.1 is already there when you install Full, apt brings the
plugin along, and you can skip the second line. Without OpenRGB 1.1,
Full installs as usual and leaves the plugin out.

apt keeps that OpenRGB through updates, because Ubuntu's is an older
version. The plugin package is built for 1.1. If you install another
OpenRGB release later, apt removes the plugin.
