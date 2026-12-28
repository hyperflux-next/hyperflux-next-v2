#!/bin/bash
# SPDX-License-Identifier: GPL-2.0-only
#
# install-test.sh BUILD VERSION
#
# Runs as root in a fresh container of BUILD's image (fedora-45, arch), with
# the built packages in /dist/BUILD and the source tree in /src. Installs
# Core and runs the installed bridge and device keeper, each as its own
# user, against the simulator that package.sh kept from the build (no real
# device is involved). Then installs Full with the distribution's stock
# OpenRazer on top, checks what users rely on, and loads the OpenRGB plugin
# into the OpenRGB it's built for. OpenRazer's own driver takes Full's place
# and the other way round, and at the end everything is removed. Core has no
# kernel module. Kernel headers are there for Full's OpenRazer drivers.
# scripts/package.sh starts it.

set -euo pipefail

target=${1%%-*} release=${1#"${1%%-*}"} version=$2 pkgs=/dist/$1
release=${release#-}
openrazer=3.12.5
# Daemon releases checked against this driver. 3.12.5 changed the daemon's
# version string and nothing else, and Arch, Debian and Ubuntu ship 3.12.4.
daemons=("$openrazer" 3.12.4)
group=plugdev
stock=(openrazer-daemon python3-openrazer) stock_driver=openrazer-driver-dkms
# Whose OpenRGB loads the plugin: the distribution's own, openrgb.org's
# (official) or none. The packages that come with it are removed at the end.
openrgb=own openrgb_pkgs=(openrgb)
units=/usr/lib/systemd/system rules=/usr/lib/udev/rules.d
# Fedora and openSUSE put the bridge, the keeper and the proxy in libexec,
# for SELinux (Makefile, LIBEXECDIR).
case $target in
fedora | opensuse) libexec=/usr/libexec/hyperflux-next ;;
*) libexec=/usr/lib/hyperflux-next ;;
esac
bridge_bin=$libexec/hyperflux-next-bridge
keeper_bin=$libexec/hyperflux-next-keeper
proxy_bin=$libexec/hyperflux-next-proxy
plugin=/usr/lib/openrgb/plugins/hyperflux-next-openrgb.so
full_json=/usr/share/hyperflux-next/components/full.json
# OpenRGB 1.1 from openrgb.org, which the Ubuntu and Fedora plugin packages
# are built for, and the hidapi-hotplug packages it needs: the files the
# install guides name.
openrgb_org=https://codeberg.org/OpenRGB/OpenRGB/releases/download/release_1.1
hidapi_org=https://codeberg.org/OpenRGB/hidapi-hotplug/releases/download/hidapi-hotplug-0.15.0
fail() { echo "install-test: $*" >&2; exit 1; }
pkg() { find "$pkgs" -maxdepth 1 -name "hyperflux-next-v2-$1[-_][0-9]*" ! -name '*.sig' | head -n 1; }

case $target in
arch)
    group=openrazer stock=(openrazer-daemon python-openrazer)
    get() { pacman -S --noconfirm --needed "$@"; }
    add() { pacman -U --noconfirm "$@"; }
    # swap also removes the packages that conflict, as people are told to.
    # 4 is pacman's question about that, which --noconfirm answers with no.
    swap() { if [ -f "$1" ]; then add --ask 4 "$@"; else get --ask 4 "$@"; fi; }
    remove() { pacman -Rns --noconfirm "$@"; }
    installed() { grep -qx "$1" < <(pacman -Qq); } # -Q alone also matches what a package provides
    contents() { pacman -Qlq "$1"; }
    daemon_version() { pacman -Q openrazer-daemon | awk '{print $2}'; }
    pacman -Syu --noconfirm
    get linux-headers linux-lts-headers
    ;;
ubuntu | debian)
    export DEBIAN_FRONTEND=noninteractive
    get() { apt-get install -y --no-install-recommends "$@"; }
    add() { get "$@"; }
    swap() { get "$@"; }
    remove() { apt-get purge -y "$@"; }
    installed() { grep -q '^install ok installed' < <(dpkg-query -W -f '${Status}' "$1" 2>/dev/null); }
    contents() { dpkg-query -L "$1"; }
    daemon_version() { dpkg-query -W -f '${Version}' openrazer-daemon; }
    # Maintainer scripts must not start services. This makes any try fail.
    printf '#!/bin/sh\nexit 101\n' >/usr/sbin/policy-rc.d
    chmod 0755 /usr/sbin/policy-rc.d
    apt-get update
    if [ "$target" = ubuntu ]; then get linux-headers-generic; else get linux-headers-amd64; fi
    # Ubuntu 26.10's is from before 1.0.
    if dpkg --compare-versions "$(apt-cache show --no-all-versions openrgb | sed -n 's/^Version: //p')" lt 1.0~; then
        openrgb=official openrgb_pkgs+=(libhidapi-hotplug-hidraw0 libhidapi-hotplug-libusb0)
        official=("4c12ad429aad50b6e38ff7a04be37268a2401b76884d4067f70ed9df37ebbd2d $hidapi_org/libhidapi-hotplug-hidraw0_0.15.0-1_trixie_amd64.deb"
            "ff4c563d396a80acd876454bf831af3e6578e4bd1d0b5b47990f75e6577450a6 $hidapi_org/libhidapi-hotplug-libusb0_0.15.0-1_trixie_amd64.deb"
            "45d1ecf6a5d7b8e309ec6edd45a5759eac4eff14101ed210a87b88d121747d25 $openrgb_org/openrgb_1.1_amd64_trixie_8e16de2.deb")
    fi
    ;;
fedora | opensuse)
    stock_driver="openrazer-kernel-modules-dkms"
    if [ "$target" = fedora ]; then
        openrgb=official openrgb_pkgs+=(hidapi-hotplug)
        swap() { get --allowerasing "$@"; }
        get() { dnf install -y --setopt=install_weak_deps=False "$@"; }
        remove() { dnf remove -y "$@"; }
        # OpenRazer's own repository, built for each Fedora release.
        repos=/etc/yum.repos.d obs=Fedora_${release^}
        official=("8c63bf116e21781e9bd92735f766b160c334920279b0700326c08ce19311d56c $hidapi_org/hidapi-hotplug-0.15.0-3.fc43.x86_64.rpm"
            "769a625caf492d8dfdf6b68223c8146ac7bb4ec3bcdafe1c54be39a767f62739 $openrgb_org/openrgb_1.1_x86_64_f44_8e16de2.rpm")
        get kernel-devel
    else
        openrgb=none openrgb_pkgs=()
        swap() { get --force-resolution "$@"; }
        get() { zypper --non-interactive install --no-recommends --allow-unsigned-rpm "$@"; }
        remove() { zypper --non-interactive remove "$@"; }
        repos=/etc/zypp/repos.d obs=openSUSE_Tumbleweed
        get kernel-default-devel
    fi
    add() { get "$@"; }
    installed() { rpm -q "$1" >/dev/null 2>&1; }
    contents() { rpm -ql "$1"; }
    daemon_version() { rpm -q --qf '%{VERSION}' openrazer-daemon; }
    ;;
*) fail "unknown target $target" ;;
esac

# Kernel headers without a kernel: point /lib/modules/*/build at them so
# DKMS builds against every set, like it would on a real system.
kernels=
for dir in /usr/lib/modules/*/build /usr/src/kernels/* /usr/src/linux-*-obj/*/*; do
    [ -f "$dir/include/config/kernel.release" ] || continue
    kernel=$(cat "$dir/include/config/kernel.release")
    case " $kernels " in *" $kernel "*) continue ;; esac
    kernels="$kernels $kernel"
    [ -e "/lib/modules/$kernel/build" ] || { mkdir -p "/lib/modules/$kernel"; ln -s "$dir" "/lib/modules/$kernel/build"; }
done
[ -n "$kernels" ] || fail "no kernel headers installed"

built() { # module version: build it for every kernel and check the result
    for kernel in $kernels; do
        dkms build --force -m "$1" -v "$2" -k "$kernel" >&2
        modules=$(find "/var/lib/dkms/$1/$2/$kernel" -name '*.ko*')
        [ -n "$modules" ] || fail "$1 wasn't built for $kernel"
        for ko in $modules; do
            [ "$(modinfo -F vermagic "$ko" | cut -d' ' -f1)" = "$kernel" ] || fail "$ko has the wrong vermagic"
        done
        echo "$modules"
    done
}

no_enabled_units() {
    if grep -q . < <(find /etc/systemd -name '*hyperflux*'); then fail "installing enabled a unit"; fi
}

within() { # seconds command...: whether the command succeeds in time
    local deadline=$((SECONDS + $1))
    shift
    until "$@"; do
        [ "$SECONDS" -lt "$deadline" ] || return 1
        sleep 0.2
    done
}

# Like the unit: user hyperflux-next, group hyperflux, and the supplementary
# group hyperflux-next. An array, not a function: a function in the
# background is a subshell, and $! would be its pid instead of the program's.
as_bridge=(setpriv --reuid=hyperflux-next --regid=hyperflux --init-groups)
as_keeper=(setpriv --reuid=hyperflux-keeper --regid=hyperflux --init-groups)

# The installed bridge and keeper on the simulator, in the runtime directory
# systemd would make for the bridge. hyperfluxctl reaches the bridge through
# the system socket, and each daemon checks the other's user on theirs.
bridge_on_simulator() {
    local sim=$pkgs/test/hyperflux-next-sim work
    [ -x "$sim" ] || fail "$sim is missing; package.sh keeps it from the build"
    work=$(mktemp -d)
    chown hyperflux-next "$work"
    chmod 0755 "$work"
    install -d -m 2750 -o hyperflux-next -g hyperflux /run/hyperflux-next
    "${as_bridge[@]}" "$sim" --socket "$work/sim.sock" </dev/null >"$work/sim.log" 2>&1 &
    local sim_pid=$!
    within 10 test -S "$work/sim.sock" || { cat "$work/sim.log" >&2; fail "the simulator didn't start"; }
    # The keepers below read it too.
    chmod 0666 "$work/sim.sock"
    "${as_bridge[@]}" "$bridge_bin" --sim "$work/sim.sock" 2>"$work/bridge.log" &
    local bridge_pid=$!
    within 10 test -S /run/hyperflux-next/bridge.sock || { cat "$work/bridge.log" >&2; fail "the bridge didn't start"; }
    # Another member of the hyperflux group reaches the keeper's socket, and
    # is turned away for its uid.
    setpriv --reuid=65534 --regid=hyperflux --clear-groups "$keeper_bin" --sim "$work/sim.sock" 2>"$work/other.log" &
    local other_pid=$!
    within 10 grep -q 'refused a device keeper: it runs as the wrong user' "$work/bridge.log" ||
        { cat "$work/bridge.log" "$work/other.log" >&2; fail "the bridge took a keeper of another user"; }
    kill "$other_pid"
    wait "$other_pid" 2>/dev/null || true
    "${as_keeper[@]}" "$keeper_bin" --sim "$work/sim.sock" 2>"$work/keeper.log" &
    local keeper_pid=$!
    within 10 grep -q 'connected to the bridge' "$work/keeper.log" ||
        { cat "$work/bridge.log" "$work/keeper.log" >&2; fail "the keeper didn't reach the bridge"; }
    # The bridge probes both batteries as soon as it admits the receiver.
    expected=$'Razer Basilisk V3 Pro 35K: 79% charging\nRazer DeathStalker V2 Pro TKL: 64%'
    batteries() { [ "$(hyperfluxctl battery 2>&1)" = "$expected" ]; }
    within 10 batteries || { hyperfluxctl battery >&2; cat "$work/bridge.log" >&2; fail "the batteries didn't arrive"; }
    echo "The installed bridge on the simulator:"
    hyperfluxctl battery
    hyperfluxctl devices --json | grep -F '"device_id": "keyboard-0296"' >/dev/null || fail "hyperfluxctl devices doesn't list the keyboard"
    # The keeper made the battery devices the bridge asked for.
    within 10 grep -q 'simulated battery Razer Basilisk V3 Pro 35K: 79% charging' "$work/keeper.log" ||
        { cat "$work/keeper.log" >&2; fail "the keeper didn't show the mouse's battery"; }
    # The hyperflux group may use the system socket, everyone else may not.
    setpriv --reuid=65534 --regid=hyperflux --clear-groups hyperfluxctl battery >/dev/null ||
        fail "a member of hyperflux can't reach the bridge"
    if setpriv --reuid=65534 --regid=65534 --clear-groups hyperfluxctl battery >/dev/null 2>&1; then
        fail "a user outside hyperflux reached the bridge"
    fi
    # Through the proxy they do. It runs as the user with the hyperflux
    # group, as hyperflux-next-client@.service starts it.
    install -d -o 65534 -m 0700 "$work/user"
    setpriv --reuid=65534 --regid=hyperflux --clear-groups "$proxy_bin" --listen "$work/user/bridge.sock" \
        2>"$work/proxy.log" &
    local proxy_pid=$!
    within 10 test -S "$work/user/bridge.sock" || { cat "$work/proxy.log" >&2; fail "the proxy didn't start"; }
    HYPERFLUX_NEXT_SOCKET=$work/user/bridge.sock setpriv --reuid=65534 --regid=65534 --clear-groups \
        hyperfluxctl battery >/dev/null || { cat "$work/proxy.log" >&2; fail "the proxy didn't get its user to the bridge"; }
    kill "$proxy_pid"
    wait "$proxy_pid" 2>/dev/null || true
    kill -TERM "$keeper_pid"
    wait "$keeper_pid" || { cat "$work/keeper.log" >&2; fail "the keeper didn't stop cleanly"; }
    kill -TERM "$bridge_pid"
    wait "$bridge_pid" || { cat "$work/bridge.log" >&2; fail "the bridge didn't stop cleanly"; }
    for socket in bridge keeper; do
        [ ! -e "/run/hyperflux-next/$socket.sock" ] || fail "the bridge left $socket.sock behind"
    done
    kill "$sim_pid"
    wait "$sim_pid" 2>/dev/null || true
    rm -rf "$work" /run/hyperflux-next
}

# The openrgb.org packages, checked against the checksums above.
official_openrgb() {
    local dir entry files=() stub
    dir=$(mktemp -d) stub=$(mktemp -d)
    for entry in "${official[@]}"; do
        curl -fsSL --retry 5 --retry-all-errors -o "$dir/${entry##*/}" "${entry#* }"
        echo "${entry%% *}  $dir/${entry##*/}" | sha256sum -c --quiet || fail "${entry##*/} has changed"
        files+=("$dir/${entry##*/}")
    done
    # Their postinst runs "udevadm trigger", which would replay every
    # device of the machine running this if the container could write /sys.
    printf '#!/bin/sh\nexit 0\n' >"$stub/udevadm"
    chmod 0755 "$stub/udevadm"
    PATH=$stub:$PATH add "${files[@]}"
}

# OpenRGB without a display and with an empty configuration has to find
# the plugin in its system plugin directory.
openrgb_loads_plugin() {
    local work pid tries=0
    work=$(mktemp -d)
    mkdir "$work/config"
    mkdir -m 0700 "$work/runtime"
    QT_QPA_PLATFORM=offscreen XDG_RUNTIME_DIR=$work/runtime HYPERFLUX_NEXT_SOCKET=$work/no-bridge.sock \
        openrgb --config "$work/config" --nodetect --noautoconnect --verbose >"$work/log" 2>&1 &
    pid=$!
    until grep -q 'Loaded plugin HyperFlux Next' "$work/log"; do
        if ! kill -0 "$pid" 2>/dev/null || [ "$tries" -ge 60 ]; then
            cat "$work/log" >&2
            fail "OpenRGB didn't load $plugin"
        fi
        tries=$((tries + 1))
        sleep 0.5
    done
    # It has to survive building its page and failing to connect.
    sleep 2
    kill -0 "$pid" 2>/dev/null || { cat "$work/log" >&2; fail "OpenRGB stopped after loading $plugin"; }
    grep 'Loaded plugin HyperFlux Next' "$work/log"
    kill "$pid"
    wait "$pid" 2>/dev/null || true
}

echo "== Settings, without anything else of ours"
add "$(pkg settings)"
if installed hyperflux-next-v2-linux; then fail "the settings package brought Core along"; fi
[ "$(hyperflux-next-settings --version)" = "$version" ] || fail "hyperflux-next-settings doesn't report $version"
# The machine running this can have a device plugged in.
hyperflux-next-settings | grep '^{"devices":\[' >/dev/null || fail "hyperflux-next-settings gave no list"
contents hyperflux-next-v2-settings | grep '^/usr/share/man/man1/hyperflux-next-settings\.1' >/dev/null ||
    fail "the settings man page is missing"

echo "== Core"
add "$(pkg linux)"
no_enabled_units
if command -v dkms >/dev/null && grep -q . < <(dkms status); then fail "Core registered a DKMS module"; fi
getent group hyperflux >/dev/null || fail "no hyperflux group"
for user in hyperflux-next hyperflux-keeper; do
    getent passwd "$user" >/dev/null || fail "no $user user"
    grep -qx hyperflux < <(id -nG "$user" | tr ' ' '\n') || fail "$user isn't in the hyperflux group"
done
for file in /usr/bin/hyperfluxctl "$bridge_bin" "$keeper_bin" "$proxy_bin" "$rules/99-hyperflux-next.rules" \
    /usr/lib/modules-load.d/hyperflux-next.conf /usr/lib/sysusers.d/hyperflux-next.conf \
    "$units/hyperflux-next-bridge.service" "$units/hyperflux-next-keeper.service" \
    "$units/hyperflux-next-client@.socket" \
    "$units/hyperflux-next-client@.service" /usr/share/bash-completion/completions/hyperfluxctl \
    /usr/share/zsh/site-functions/_hyperfluxctl /usr/share/fish/vendor_completions.d/hyperfluxctl.fish; do
    [ -e "$file" ] || fail "$file is missing"
done
# From the package's file list: container images often skip man pages.
contents hyperflux-next-v2-linux | grep '^/usr/share/man/man1/hyperfluxctl\.1' >/dev/null || fail "the man page is missing"
grep -qF "$version" < <(hyperfluxctl --version) || fail "hyperfluxctl doesn't report $version"
[ "$("$bridge_bin" --version)" = "$version" ] || fail "the bridge doesn't report $version"
[ "$("$keeper_bin" --version)" = "$version" ] || fail "the keeper doesn't report $version"
[ "$("$proxy_bin" --version)" = "$version" ] || fail "the proxy doesn't report $version"
grep -qx "ExecStart=$bridge_bin" "$units/hyperflux-next-bridge.service" || fail "the bridge unit doesn't start $bridge_bin"
grep -qx "ExecStart=$keeper_bin" "$units/hyperflux-next-keeper.service" || fail "the keeper unit doesn't start $keeper_bin"
grep -qx "ExecStart=$proxy_bin" "$units/hyperflux-next-client@.service" || fail "the client unit doesn't start $proxy_bin"
# Names are resolved: this also fails when the group is missing.
udevadm verify "$rules/99-hyperflux-next.rules" >/dev/null || fail "udevadm rejects 99-hyperflux-next.rules"
scratch=$(mktemp -d)
for unit in socket service; do
    cp "$units/hyperflux-next-client@.$unit" "$scratch/hyperflux-next-client@1000.$unit"
done
systemd-analyze verify --man=no "$units/hyperflux-next-bridge.service" \
    "$units/hyperflux-next-keeper.service" "$scratch"/* ||
    fail "systemd-analyze rejects the units"
rm -rf "$scratch"
# What the install guides tell people to enable.
systemctl enable hyperflux-next-bridge.service hyperflux-next-client@1000.socket
for link in multi-user.target.wants/hyperflux-next-bridge.service \
    user-runtime-dir@1000.service.wants/hyperflux-next-client@1000.socket; do
    [ -L "/etc/systemd/system/$link" ] || fail "enabling didn't create $link"
done
systemctl disable hyperflux-next-bridge.service hyperflux-next-client@1000.socket
no_enabled_units
bridge_on_simulator

echo "== Full with the stock OpenRazer"
full=("$(pkg openrazer-driver-dkms)" "$(pkg full)")
# Arch's Full depends on the plugin package. The others recommend it.
[ "$target" != arch ] || full+=("$(pkg openrgb-plugin)")
add "${full[@]}"
case $target in
arch | ubuntu | debian) get "${stock[@]}" ;;
*)
    # OpenRazer for Fedora and openSUSE comes from its own OBS project.
    # Trust its key only if it's the one this test knows.
    url=https://download.opensuse.org/repositories/hardware:/razer/$obs
    curl -fsSL "$url/repodata/repomd.xml.key" -o /tmp/obs.key
    fpr=$(gpg --show-keys --with-colons /tmp/obs.key | awk -F: '$1 == "fpr" {print $10; exit}')
    [ "$fpr" = E96C496E4E77C159C2FCA053062F9FD4D6D11CE4 ] || fail "unexpected OBS key $fpr"
    rpm --import /tmp/obs.key
    curl -fsSL "$url/hardware:razer.repo" -o "$repos/hardware_razer.repo"
    get "${stock[@]}"
    ;;
esac
no_enabled_units
if installed "$stock_driver"; then fail "the distribution's $stock_driver was installed next to Full"; fi
daemon=$(daemon_version) checked=
for known in "${daemons[@]}"; do
    case $daemon in
    "$known"[-+~]* | "$known") checked=$known ;;
    esac
done
[ -n "$checked" ] ||
    fail "openrazer-daemon is $daemon, but the packaged driver is $openrazer: rebuild against it"
getent group "$group" >/dev/null || fail "no $group group"
grep -qF "\"version\":\"$version\"" "$full_json" || fail "full.json names another version"
grep -qF "GROUP=\"$group\"" "$rules/99-hyperflux-next-settings.rules" || fail "the settings rule names another group"
for file in 69-hyperflux-next-openrazer-access.rules 70-hyperflux-next-openrazer-keys.rules 99-razer.rules \
    99-hyperflux-next-settings.rules; do
    udevadm verify "$rules/$file" >/dev/null || fail "udevadm rejects $file"
done
# An assignment: a failed build stops the test here.
modules=$(built openrazer-driver "$openrazer")
echo "openrazer-driver $openrazer built for$kernels"
for ko in $modules; do
    case $ko in *razerkbd* | *razermouse*)
        [ "$(modinfo -F hyperflux_native_transport "$ko")" = razer-feature-report-v1 ] ||
            fail "$ko doesn't advertise the HyperFlux transport" ;;
    esac
done

echo "== OpenRGB plugin"
ours=(hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms hyperflux-next-v2-linux)
case $openrgb in
own)
    get openrgb
    [ "$target" = arch ] || add "$(pkg openrgb-plugin)"
    ;;
official)
    [ ! -e "$plugin" ] || fail "Full installed $plugin without OpenRGB 1.1"
    if add "$(pkg openrgb-plugin)" >/dev/null 2>&1; then
        fail "the plugin package installed next to the distribution's own OpenRGB"
    fi
    official_openrgb
    add "$(pkg openrgb-plugin)"
    ;;
none)
    [ -z "$(pkg openrgb-plugin)" ] || fail "an openrgb-plugin package was built for openSUSE, which has no OpenRGB for it"
    [ ! -e "$plugin" ] || fail "$plugin is installed"
    ;;
esac
if [ -e "$plugin" ]; then
    ours=(hyperflux-next-v2-openrgb-plugin "${ours[@]}")
    openrgb_loads_plugin
fi

echo "== OpenRazer's own driver in Full's place"
# As updates-removal.md says. On Arch, Full goes first, as pacman won't
# remove a driver that Full depends on.
[ "$target" != arch ] || remove hyperflux-next-v2-full
# OpenRazer's RPM builds for the running kernel, which has no headers here,
# and dnf then reports a failure. What counts is what's installed.
swap "$stock_driver" || true
for name in "$stock_driver" openrazer-daemon hyperflux-next-v2-linux; do
    installed "$name" || fail "$name was removed with Full"
done
for name in hyperflux-next-v2-full hyperflux-next-v2-openrazer-driver-dkms; do
    if installed "$name"; then fail "$name is still installed"; fi
done

echo "== Full over OpenRazer's own driver"
swap "${full[@]}"
if installed "$stock_driver"; then fail "$stock_driver is still installed"; fi
installed openrazer-daemon || fail "openrazer-daemon was removed with its driver"
# The two drivers can share a DKMS version, and then the one that leaves can
# take the other's registration along. Arch's DKMS hook does nothing for
# headers without their kernel, so there the test builds it as above.
if [ "$target" = arch ]; then
    modules=$(built openrazer-driver "$openrazer")
else
    dkms status -m openrazer-driver -v "$openrazer" | grep . || fail "DKMS doesn't know Full's driver"
    modules=$(find "/var/lib/dkms/openrazer-driver/$openrazer" -name 'razerkbd.ko*' -path '*/module/*')
fi
for ko in $modules; do
    case $ko in *razerkbd* | *razermouse*)
        [ -n "$(modinfo -F hyperflux_native_transport "$ko")" ] || fail "$ko was built from OpenRazer's own sources" ;;
    esac
done

echo "== Removal"
remove "${stock[@]}" "${openrgb_pkgs[@]}" "${ours[@]}" hyperflux-next-v2-settings
# pacman -Rns may take dkms itself away. Look at what DKMS leaves on disk.
for path in "$libexec" /usr/bin/hyperfluxctl /usr/bin/hyperflux-next-settings \
    "$rules/99-hyperflux-next.rules" "$rules/99-hyperflux-next-settings.rules" \
    "$units/hyperflux-next-bridge.service" "$units/hyperflux-next-keeper.service" "$full_json" "$plugin" \
    "/usr/src/openrazer-driver-$openrazer" /var/lib/dkms/openrazer-driver; do
    [ ! -e "$path" ] || fail "$path is still there"
done
# The docs say the system users stay, as distributions keep them.
for user in hyperflux-next hyperflux-keeper; do
    getent passwd "$user" >/dev/null || fail "removal deleted the $user user"
done
echo "install-test: $target passed"
