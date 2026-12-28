# Without the receiver

Some settings live in the mouse or keyboard itself, and OpenRazer has no
command for them. On a HyperFlux V2 receiver the bridge changes them. With
the device on its cable or its own dongle, the package
`hyperflux-next-v2-settings` does it, next to OpenRazer. It needs no mat
and none of our other packages.

| Device | Settings | On its cable | On its own dongle |
| --- | --- | --- | --- |
| Basilisk V3 Pro 35K | tracking distance, charge limit, Smart Dimming, scroll speed and acceleration | tested | not tested |
| DeathStalker V2 Pro TKL | idle dimming, power saving | tested | not tested |

Install OpenRazer first, from your distribution or openrazer.github.io. Then
add our repository as in step 1 of the guide for
[Arch](install-arch.md), [Ubuntu or Debian](install-apt.md) or
[Fedora or openSUSE](install-rpm.md), and install the package in place of
Full:

```sh
sudo pacman -S hyperflux-next-v2-settings       # Arch
sudo apt install hyperflux-next-v2-settings     # Ubuntu, Debian
sudo dnf install hyperflux-next-v2-settings     # Fedora
sudo zypper install hyperflux-next-v2-settings  # openSUSE
```

On a cable the DeathStalker's switch has to be off. On 2.4 GHz it stays with
its receiver or dongle.

You have to be in the group OpenRazer asks for (`openrazer` on Arch,
`plugdev` elsewhere). If OpenRazer works for you, you already are.

The package has one command. Apps run it for you, but you can too:

```sh
hyperflux-next-settings          # which devices it can do this for
hyperflux-next-settings 00cc     # the 35K's settings
hyperflux-next-settings 00cc --set '{"charge-limit":{"on":true,"percent":80}}'
```

The names and values are the ones in the
[client protocol](../protocol.md#settings). `"access":false` in the list
means that you aren't in the group, or that the device was plugged in before
the package came. Plug it in again.

OpenRazer and this command can't ask the device at the same time: each
would pick up the other's answers. So the command stops OpenRazer's
service for a few milliseconds and lets it go on, once per question. Lights
drawn by an app can hang for a frame.

Nothing runs in the background. Buttons, macros and profiles aren't part
of this.
