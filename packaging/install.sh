#!/bin/sh
# SPDX-License-Identifier: GPL-2.0-only
#
# install.sh [--core] [--yes]
#
# The install guides' steps in one go, for
#   curl -fsSL https://hyperflux-next.github.io/hyperflux-next-v2/install.sh | sh
# It adds the project's package repository and signing key, installs Full
# (Core with --core) with the kernel headers DKMS needs, enables the bridge
# and your socket, and offers to reboot. On image-based Fedora and openSUSE
# it layers Core, as Full can't be installed there. The package manager
# shows what it will change and asks first, unless --yes answers for you.
# Running it again does no harm.

SITE=https://hyperflux-next.github.io/hyperflux-next-v2
# The key file the release notes list, pinned by hash: any other file is
# refused. pacman is told to trust its primary key.
KEY_SHA256=e9238836e50b4fea26457ea1a2c29bb38c2fb63202374d4a035d33b616f1cfca
KEY_FPR=206874CADD1B64B32483E2A85FC5921DE97AF7AA
MOVING=https://github.com/hyperflux-next/hyperflux-next-v2/blob/main/docs/user/moving-from-2x.md

say() { printf '==> %s\n' "$*"; }
die() {
    printf 'install.sh: %s\n' "$*" >&2
    exit 3
}
as_root() { if [ -n "$sudo" ]; then sudo "$@"; else "$@"; fi; }
# curl alone waits five minutes for a connection that doesn't open, and
# gives up at once on a broken TLS handshake. This tries again, three times
# and whatever failed, after 20 s at most.
fetch() { curl --proto '=https' --tlsv1.2 --connect-timeout 20 --retry 3 --retry-all-errors -fsSL -o "$2" "$1"; }
# Shows a command's output only when it fails. pacman-key passes on gpg's
# trust database notes, which read like errors and aren't.
quiet() {
    out=$("$@" 2>&1) || {
        printf '%s\n' "$out" >&2
        return 1
    }
}

# A step that fails stops everything after it. die has said why already.
cleanup() {
    status=$?
    rm -rf "$tmp"
    if [ "$status" != 0 ] && [ "$status" != 3 ]; then
        echo "install.sh: stopped at the step above. The install guide for your distribution, or the one it's based on, has the same steps by hand." >&2
    fi
}

# With curl | sh the script itself is standard input, so the package
# manager's questions are asked on the terminal instead.
pm() {
    if [ -n "$yes" ]; then
        as_root "$@"
    else
        as_root "$@" </dev/tty
    fi
}

install_arch() {
    # 2.x used the same repository name, so an existing entry may still
    # point at its server. pacman-conf reads entries pulled in with Include
    # as well, which a grep of pacman.conf would miss.
    server=$(pacman-conf --repo hyperflux-next Server 2>/dev/null || true)
    case $server in
    "" | "$SITE/arch" | "$SITE/arch/") ;;
    *) die "pacman still uses the 2.x repository at $server. Remove that entry as $MOVING shows, then run this again." ;;
    esac
    say "Giving the key to pacman"
    quiet as_root pacman-key --add "$tmp/key.asc"
    quiet as_root pacman-key --lsign-key "$KEY_FPR"
    if [ -z "$server" ]; then
        say "Adding the repository to /etc/pacman.conf"
        printf '\n[hyperflux-next]\nSigLevel = Required DatabaseRequired TrustedOnly\nServer = %s/arch\n' "$SITE" |
            as_root tee -a /etc/pacman.conf >/dev/null
    fi
    # pacman keeps a repository's package list after its entry is removed,
    # and one left by 2.x is signed with the old key. Fetch ours fresh.
    sync=$(pacman-conf DBPath)sync
    as_root rm -f "$sync/hyperflux-next.db" "$sync/hyperflux-next.db.sig" \
        "$sync/hyperflux-next.files" "$sync/hyperflux-next.files.sig"
    pkgs=hyperflux-next-v2-linux
    if [ "$edition" = full ]; then
        pkgs=hyperflux-next-v2-full
        # Each Arch kernel package puts its name in /usr/lib/modules/*/pkgbase,
        # so the loop also catches linux-cachyos or Manjaro's linux612. A
        # kernel whose headers no repository has, such as one built from the
        # AUR, is skipped.
        for f in /usr/lib/modules/*/pkgbase; do
            [ -r "$f" ] || continue
            kernel=$(cat "$f")
            case " $pkgs " in *" $kernel-headers "*) continue ;; esac
            pacman -Si "$kernel-headers" >/dev/null 2>&1 && pkgs="$pkgs $kernel-headers"
        done
    fi
    say "Installing $pkgs"
    # With --noconfirm, pacman answers no when asked to remove a conflicting
    # package, so it would stop at Arch's openrazer-driver-dkms. --ask 4
    # answers yes to that question.
    # shellcheck disable=SC2086
    pm pacman -Syu --needed ${yes:+--noconfirm --ask 4} $pkgs
}

install_apt() {
    say "Adding the key and the repository"
    as_root install -d -m 0755 /etc/apt/keyrings
    as_root install -m 0644 "$tmp/key.asc" /etc/apt/keyrings/hyperflux-next.asc
    fetch "$SITE/$target/$suite.sources" "$tmp/sources"
    as_root install -m 0644 "$tmp/sources" /etc/apt/sources.list.d/hyperflux-next.sources
    as_root apt-get update
    pkgs=hyperflux-next-v2-linux
    if [ "$edition" = full ]; then
        headers=linux-headers-generic
        [ "$target" = debian ] && headers=linux-headers-amd64
        pkgs="hyperflux-next-v2-full $headers"
    fi
    say "Installing $pkgs"
    # shellcheck disable=SC2086
    pm apt-get install ${yes:+-y} $pkgs
}

install_dnf() {
    say "Adding the key and the repository"
    as_root rpm --import "$tmp/key.asc"
    fetch "$SITE/fedora/hyperflux-next.repo" "$tmp/repo"
    as_root install -m 0644 "$tmp/repo" /etc/yum.repos.d/hyperflux-next.repo
    pkgs=hyperflux-next-v2-linux
    erase=
    if [ "$edition" = full ]; then
        pkgs="hyperflux-next-v2-full kernel-devel"
        rpm -q openrazer-kernel-modules-dkms >/dev/null 2>&1 && erase=--allowerasing
    fi
    say "Installing $pkgs"
    # shellcheck disable=SC2086
    pm dnf install ${yes:+-y} $erase $pkgs
}

# Silverblue, Kinoite, Bazzite. rpm-ostree reads the key from a file, and
# --apply-live makes Core usable now, so its units can be enabled; the next
# boot keeps it. rpm-ostree does one thing at a time, so an update the system
# is making (Zincati, Bazzite's updater) is waited for. One that waits for a
# reboot can't be applied live: Core goes onto it, and the units come after.
install_rpm_ostree() {
    say "Adding the key and the repository"
    as_root install -m 0644 "$tmp/key.asc" /etc/pki/rpm-gpg/RPM-GPG-KEY-hyperflux-next
    fetch "$SITE/fedora/hyperflux-next.repo" "$tmp/repo"
    sed 's|^gpgkey=.*|gpgkey=file:///etc/pki/rpm-gpg/RPM-GPG-KEY-hyperflux-next|' "$tmp/repo" >"$tmp/repo.file"
    as_root install -m 0644 "$tmp/repo.file" /etc/yum.repos.d/hyperflux-next.repo
    n=0
    while rpm-ostree status 2>/dev/null | grep -q '^State: busy'; do
        [ "$n" -gt 0 ] || say "Waiting for the system update that is running"
        n=$((n + 1))
        [ "$n" -le 180 ] || die "the system update is still running after 30 minutes. Run install.sh again once it has finished."
        sleep 10
    done
    say "Layering hyperflux-next-v2-linux"
    if [ "$(rpm-ostree status --pending-exit-77 >/dev/null 2>&1; echo $?)" = 77 ]; then
        pm rpm-ostree install --idempotent hyperflux-next-v2-linux
        echo "An update waits for a reboot, and Core is layered onto it. Reboot, then run install.sh again to enable the bridge."
        exit 0
    fi
    pm rpm-ostree install --idempotent --apply-live hyperflux-next-v2-linux
}

# Aeon, Kalpa, MicroOS. Everything happens in a new snapshot, which starts
# at the next boot, so the units are enabled in there too. The snapshot
# sees none of this system's files, so the checked key goes in as text.
# --continue starts from the snapshot that boots next. An update may be
# waiting in it, and starting from the running system would drop that.
install_transactional() {
    say "Adding the key and the repository, and installing hyperflux-next-v2-linux"
    key=$(base64 -w0 "$tmp/key.asc")
    socket=
    [ -n "$uid" ] && [ "$uid" != 0 ] && socket="hyperflux-next-client@$uid.socket"
    pm transactional-update ${yes:+--non-interactive} --continue run sh -c "k=\$(mktemp) && echo $key | base64 -d >\"\$k\" &&
        rpm --import \"\$k\" && rm -f \"\$k\" &&
        { zypper -q lr hyperflux-next >/dev/null 2>&1 || zypper -q addrepo $SITE/opensuse/hyperflux-next.repo; } &&
        zypper ${yes:+--non-interactive} install hyperflux-next-v2-linux &&
        systemctl enable hyperflux-next-bridge.service $socket"
    enabled=yes
}

install_zypper() {
    uri=$(zypper -q lr hyperflux-next 2>/dev/null | sed -n 's/^URI *: *//p')
    case $uri in
    "" | "$SITE"/*) ;;
    *) die "zypper still uses the 2.x repository at $uri. Remove it as $MOVING shows, then run this again." ;;
    esac
    say "Adding the key and the repository"
    as_root rpm --import "$tmp/key.asc"
    [ -n "$uri" ] || as_root zypper -q addrepo "$SITE/opensuse/hyperflux-next.repo"
    # shellcheck disable=SC2086
    pm zypper ${yes:+--non-interactive} refresh hyperflux-next
    pkgs=hyperflux-next-v2-linux
    resolve=
    if [ "$edition" = full ]; then
        pkgs="hyperflux-next-v2-full kernel-default-devel"
        [ -n "$yes" ] && rpm -q openrazer-kernel-modules-dkms >/dev/null 2>&1 && resolve=--force-resolution
    fi
    say "Installing $pkgs"
    # shellcheck disable=SC2086
    pm zypper ${yes:+--non-interactive} install $resolve $pkgs
}

# The site's list of releases it has packages for (packaging/releases):
# TARGET RELEASE SUITE lines, "-" for none. listed TARGET prints that
# target's "RELEASE SUITE" pairs.
listed() {
    while read -r t r s; do [ "$t" = "$1" ] && echo "$r $s"; done <"$tmp/releases"
}

# The releases in words, as the site's page says them: Arch Linux, Ubuntu
# 26.10, Debian 14, Fedora 44 and 45, and openSUSE Tumbleweed.
supported() {
    said='' group='' last=''
    while read -r t r _; do
        case $t in
        arch) n="Arch Linux" ;;
        ubuntu) n=Ubuntu ;;
        debian) n=Debian ;;
        fedora) n=Fedora ;;
        opensuse) n="openSUSE Tumbleweed" ;;
        *) continue ;;
        esac
        [ "$r" = - ] && r=
        if [ "$t" = "$last" ]; then
            group="$group and $r"
        else
            [ -n "$group" ] && said=${said:+$said, }$group
            group=$n${r:+ $r} last=$t
        fi
    done <"$tmp/releases"
    if [ -n "$said" ]; then printf '%s, and %s' "$said" "$group"; else printf '%s' "$group"; fi
}

# Sets target to the site's directory for this system, and suite for APT. A
# derivative lists the distribution it's based on in ID_LIKE. The release
# then comes from UBUNTU_CODENAME on Ubuntu's derivatives, DEBIAN_CODENAME
# or /etc/debian_version on Debian's, and VERSION_ID on Fedora's, which use
# Fedora's numbers.
detect() {
    if [ -r /etc/os-release ]; then
        # shellcheck disable=SC1091
        . /etc/os-release
    elif [ -r /usr/lib/os-release ]; then
        # shellcheck disable=SC1091
        . /usr/lib/os-release
    else
        die "can't tell which distribution this is"
    fi
    name=${PRETTY_NAME:-${NAME:-this system}}
    target='' suite=''
    case " ${ID:-} ${ID_LIKE:-} " in
    *" arch "*) target=arch ;;
    *" ubuntu "*)
        base=${UBUNTU_CODENAME:-${VERSION_CODENAME:-}}
        for pair in $(listed ubuntu | tr ' ' :); do
            [ "$base" = "${pair#*:}" ] && target=ubuntu suite=$base
        done
        if [ -z "$target" ] && [ "${ID:-}" != ubuntu ] && [ -n "$base" ]; then
            have=''
            for pair in $(listed ubuntu | tr ' ' :); do
                have="${have:+$have and }Ubuntu ${pair%:*} (${pair#*:})"
            done
            die "$name is based on Ubuntu $base, and the packages are for $have."
        fi
        ;;
    *" debian "*)
        if [ "${ID:-}" = debian ]; then
            base=${VERSION_CODENAME:-}:${VERSION_ID:-}
        else
            base=${DEBIAN_CODENAME:-}:$(cat /etc/debian_version 2>/dev/null || true)
        fi
        for pair in $(listed debian | tr ' ' :); do
            r=${pair%:*} s=${pair#*:}
            case $base in "$s":* | *:"$r" | *:"$r".* | *:"$s"/*) target=debian suite=$s ;; esac
        done
        ;;
    *" fedora "*)
        for pair in $(listed fedora | tr ' ' :); do
            [ "${VERSION_ID:-}" = "${pair%:*}" ] && target=fedora
        done
        ;;
    *" opensuse-tumbleweed "*) target=opensuse ;;
    esac
    [ -n "$target" ] || die "$name isn't supported. HyperFlux Next V2 has packages for $(supported), and distributions based on those releases can use them."
}

enable_units() {
    say "Enabling the bridge and your socket"
    units=hyperflux-next-bridge.service
    # openSUSE ships dkms.service turned off, and the driver package leaves
    # installing the OpenRazer drivers to it at the next boot.
    [ "$target" = opensuse ] && [ "$edition" = full ] && units="dkms.service $units"
    [ -n "$uid" ] && [ "$uid" != 0 ] && units="$units hyperflux-next-client@$uid.socket"
    # shellcheck disable=SC2086
    as_root systemctl enable $units
}

# DKMS builds Full's drivers for the kernels that have headers. Tumbleweed
# and Debian testing keep headers for their newest kernel alone, and a system
# behind on updates gets those without the kernel. Fails when neither the
# running kernel nor the newest one installed has headers.
headers_match() {
    newest=$(for dir in /lib/modules/*; do
        if [ -e "$dir/vmlinuz" ] || [ -e "/boot/vmlinuz-${dir##*/}" ]; then echo "${dir##*/}"; fi
    done | sort -V | tail -n 1)
    [ -z "$newest" ] || [ -e "/lib/modules/$newest/build/Makefile" ] || [ -e "/lib/modules/$(uname -r)/build/Makefile" ]
}

main() {
    set -eu
    edition=full
    yes=
    for arg; do
        case $arg in
        --core) edition=core ;;
        --yes) yes=1 ;;
        *) die "usage: install.sh [--core] [--yes]" ;;
        esac
    done
    # Opening it is the test: without a terminal it's there and readable.
    if [ -z "$yes" ] && ! (: </dev/tty) 2>/dev/null; then
        die "there's no terminal to ask on. Run it with --yes to answer yes to everything."
    fi

    if [ "$(id -u)" = 0 ]; then
        sudo=
        uid=${SUDO_UID:-}
    else
        command -v sudo >/dev/null || die "this needs sudo, or run it as root"
        sudo=sudo
        uid=$(id -u)
    fi

    [ "$(uname -m)" = x86_64 ] || die "the packages are for x86_64 only"
    tmp=$(mktemp -d)
    trap cleanup EXIT
    fetch "$SITE/releases" "$tmp/releases" || die "can't download the list of releases from $SITE"
    detect
    # Artix and Devuan boot another init, and the bridge is a systemd
    # service. Stop only when PID 1 is a known other init: a minimal system
    # without systemd yet gets it with the packages.
    if ! [ -d /run/systemd/system ]; then
        case $(cat /proc/1/comm 2>/dev/null) in
        init | runit | s6-svscan | openrc-init | dinit) die "$name doesn't run systemd, and the bridge needs it." ;;
        esac
    fi
    # The last mount listed for / or /usr is the one in effect. Image-based
    # Fedora and openSUSE layer packages, and Core layers, as it adds no
    # kernel module. DKMS can't build Full's drivers into a read-only /usr.
    # Plain sh reads the list: minimal images such as Tumbleweed's container
    # have no awk.
    layer=
    mounted=
    while read -r _ dir _ opts _; do
        case $dir in / | /usr) mounted=$opts ;; esac
    done </proc/mounts
    case $mounted in
    ro*)
        if [ "$target" = fedora ] && [ -e /run/ostree-booted ]; then
            layer=rpm-ostree
        elif [ "$target" = opensuse ] && [ -x /usr/sbin/transactional-update ]; then
            layer=transactional-update
        else
            die "$name keeps /usr read-only, so the packages can't be installed on it."
        fi
        if [ "$edition" = full ]; then
            say "$name keeps /usr read-only, so Full's drivers can't be built there. Installing Core"
            edition=core
        fi
        ;;
    esac

    say "Getting the project signing key"
    fetch "$SITE/hyperflux-next-repository-key.asc" "$tmp/key.asc" || die "can't download the key from $SITE"
    got=$(sha256sum "$tmp/key.asc" | cut -d' ' -f1)
    [ "$got" = "$KEY_SHA256" ] || die "the key on $SITE isn't the one this script expects, so nothing was changed. Follow the install guide instead."

    case $target in
    arch) update="pacman -Syu"; install_arch ;;
    ubuntu | debian) update="apt full-upgrade"; install_apt ;;
    fedora) update="dnf upgrade"; if [ "$layer" = rpm-ostree ]; then install_rpm_ostree; else install_dnf; fi ;;
    opensuse) update="zypper dup"; if [ -n "$layer" ]; then install_transactional; else install_zypper; fi ;;
    esac

    [ -n "${enabled:-}" ] || enable_units
    [ -n "$uid" ] && [ "$uid" != 0 ] ||
        echo "Each desktop user also needs their socket: systemctl enable hyperflux-next-client@UID.socket"

    echo
    if [ "$edition" = full ] && ! headers_match; then
        echo "HyperFlux Next V2 is installed, but there are no headers for your kernel, $newest, and so no OpenRazer drivers yet."
        echo "Update the whole system (sudo $update) or install that kernel's headers. Then reboot and run: hyperfluxctl doctor"
        exit 0
    fi
    echo "HyperFlux Next V2 is installed. Reboot to finish, then run: hyperfluxctl doctor"
    if [ -z "$yes" ]; then
        printf 'Reboot now? [y/N] '
        read -r answer </dev/tty || answer=
        case $answer in [yY]*) as_root systemctl reboot ;; esac
    fi
}

main "$@"
