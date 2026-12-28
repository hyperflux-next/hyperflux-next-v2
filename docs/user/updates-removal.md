# Updates and removal

## Updating

HyperFlux Next V2 updates come with your normal system update. Close
OpenRGB and Polychromatic first, then run the usual command:

- Arch: `sudo pacman -Syu`
- Ubuntu and Debian: `sudo apt update && sudo apt upgrade`
- Fedora: `sudo dnf upgrade`
- openSUSE: `sudo zypper dup`

An update never starts, stops or restarts the bridge or its device
keeper. To run the new version, reboot, or restart both yourself:

```sh
sudo systemctl restart hyperflux-next-bridge.service hyperflux-next-keeper.service
```

Then run `hyperfluxctl doctor`. Until the new bridge runs, it reports
[HFX-214](troubleshooting.md#hfx-214). When an update brings new OpenRazer
drivers, Doctor reports [HFX-401](troubleshooting.md#hfx-401) until you
reboot or load them yourself.

## Going back one version

The repository keeps the previous release next to the current one. All
the HyperFlux Next V2 packages have to be at the same version, so take
every one of them back and reboot. Replace `VERSION` with the version
you want.

- Arch: pacman keeps earlier packages in its cache.

  ```sh
  sudo pacman -U /var/cache/pacman/pkg/hyperflux-next-v2-{linux,openrazer-driver-dkms,full,openrgb-plugin}-VERSION-*.pkg.tar.zst
  ```

- Ubuntu and Debian:

  ```sh
  sudo apt install hyperflux-next-v2-{linux,openrazer-driver-dkms,full,openrgb-plugin}=VERSION-1
  ```

- Fedora:

  ```sh
  sudo dnf downgrade hyperflux-next-v2-linux hyperflux-next-v2-openrazer-driver-dkms hyperflux-next-v2-full hyperflux-next-v2-openrgb-plugin
  ```

- openSUSE:

  ```sh
  sudo zypper install --oldpackage hyperflux-next-v2-{linux,openrazer-driver-dkms,full}=VERSION
  ```

Name the packages you have. With Core that is `linux` alone. On
Ubuntu and Fedora, `openrgb-plugin` is there only if you installed it.

## Moving to a new release of your distribution

Fedora's repository file follows the release by itself. Ubuntu's and
Debian's name one release, and Ubuntu turns repositories like ours off
while it upgrades. Once [install-apt.md](install-apt.md) lists your new
release, add the repository again as its step 1 shows, or run the script
on that page again.

## Removing Full and keeping Core

Core came in as a dependency of Full, so first mark it as a package you
want. Otherwise removing Full takes Core with it on Arch and Fedora. On
Ubuntu and Debian, the next `apt autoremove` does the same.

- Arch: `sudo pacman -D --asexplicit hyperflux-next-v2-linux`
- Ubuntu and Debian: `sudo apt-mark manual hyperflux-next-v2-linux`
- Fedora: `sudo dnf mark user hyperflux-next-v2-linux`

`openrazer-daemon` depends on an OpenRazer driver package, and with Full
that is ours. To keep OpenRazer and Polychromatic, put OpenRazer's own
driver back. It takes the place of ours, and Full goes too:

- Arch (answer `y` when pacman asks about the conflict):

  ```sh
  sudo pacman -Rs hyperflux-next-v2-full
  sudo pacman -S openrazer-driver-dkms
  ```

- Ubuntu and Debian: `sudo apt install openrazer-driver-dkms`
- Fedora:

  ```sh
  sudo dnf install --allowerasing openrazer-kernel-modules-dkms
  ```

- openSUSE: `sudo zypper install openrazer-kernel-modules-dkms`, then pick
  the solution that removes `hyperflux-next-v2-openrazer-driver-dkms`

If you don't use OpenRazer, remove Full and the driver instead. apt, dnf and
zypper remove `openrazer-daemon` along with them if it's still there:

- Arch: `sudo pacman -Rs hyperflux-next-v2-full`
- Ubuntu and Debian:

  ```sh
  sudo apt purge hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms
  ```

- Fedora:

  ```sh
  sudo dnf remove hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms
  ```

- openSUSE:

  ```sh
  sudo zypper remove hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms
  ```

Reboot afterwards, since our driver stays loaded until then. OpenRazer apps
can't reach the receiver's devices any more.

## Removing HyperFlux Next V2

Turn the services off first. Removing the packages doesn't do that on
every distribution.

```sh
sudo systemctl disable --now hyperflux-next-bridge.service "hyperflux-next-client@$(id -u).socket"
sudo systemctl stop hyperflux-next-keeper.service
```

Then remove the packages. With Core, name `hyperflux-next-v2-linux` alone.

- Arch:

  ```sh
  sudo pacman -Rs hyperflux-next-v2-{full,openrgb-plugin,linux}
  ```

  If `openrazer-daemon` is installed, pacman leaves our driver in place for
  it. Swap it for Arch's with `sudo pacman -S openrazer-driver-dkms`.

- Ubuntu and Debian:

  ```sh
  sudo apt purge hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms hyperflux-next-v2-linux
  ```

- Fedora:

  ```sh
  sudo dnf remove hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms hyperflux-next-v2-linux
  ```

- openSUSE:

  ```sh
  sudo zypper remove hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms hyperflux-next-v2-linux
  ```

On all but Arch, `openrazer-daemon` goes with our driver. To keep it, run
the command above that puts OpenRazer's own driver back before you remove
anything.

The DKMS copy of the OpenRazer drivers goes with its package. OpenRGB is a
separate package and stays.

The `hyperflux-next` and `hyperflux-keeper` users stay too, as do the
`hyperflux-next`, `hyperflux-keeper` and `hyperflux` groups.
Distributions keep system users.

`/var/lib/hyperflux-next` is where the bridge keeps how long each device
takes to answer. `apt purge` deletes it. On the other distributions it
stays, and `sudo rm -r /var/lib/hyperflux-next` removes it.

## Removing the repository

After the packages are gone:

- Arch: delete the `[hyperflux-next]` section from `/etc/pacman.conf`,
  then remove the key. `pacman-key --list-keys` shows its fingerprint.

  ```sh
  sudo pacman-key --delete FINGERPRINT
  ```

- Ubuntu and Debian:

  ```sh
  sudo rm /etc/apt/sources.list.d/hyperflux-next.sources /etc/apt/keyrings/hyperflux-next.asc
  sudo apt update
  ```

- Fedora: `sudo rm /etc/yum.repos.d/hyperflux-next.repo`
- openSUSE: `sudo zypper removerepo hyperflux-next`

On Fedora and openSUSE the key stays in the RPM database.
`rpm -q gpg-pubkey --qf '%{NAME}-%{VERSION}-%{RELEASE} %{SUMMARY}\n'`
lists the imported keys. Remove the HyperFlux Next V2 one with
`sudo rpm -e` and its name.
