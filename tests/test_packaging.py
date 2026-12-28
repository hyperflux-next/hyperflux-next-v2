# SPDX-License-Identifier: GPL-2.0-only
"""The packaging and the docs agree with the contracts they copy from:
error codes, devices, upstream pins, the bridge unit, the project URLs,
the package names they take over from and the install script."""

import hashlib
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parent.parent


def read(name):
    return (ROOT / name).read_text()


def makefile_var(name):
    return re.search(rf"(?m)^{name} \?= (\S+)$", read("Makefile")).group(1)


def pin(name):
    path = ROOT / name
    if not path.exists():
        pytest.skip(f"{name} is missing")
    return dict(re.findall(r"(?m)^(\w+)=(\S+)$", path.read_text()))


def test_troubleshooting_sections():
    codes = re.findall(r'"(HFX-\d{3})"', read("crates/hfx-proto/src/errors.rs"))
    sections = re.findall(r"(?m)^### (HFX-\d{3})$", read("docs/user/troubleshooting.md"))
    assert codes and set(codes) == set(sections) and len(sections) == len(set(sections))


def test_hardware_page():
    page = read("docs/user/hardware.md")
    # The plugin rows only the OpenRGB 1.1 build has.
    table = read("integrations/openrgb/src/device_table.hpp")
    newer = re.findall(r"0x(\w{4})", "".join(re.findall(r"#if HFX_OPENRGB_QT >= 6\n(.*?)#endif", table, re.S)))
    for device in tomllib.loads(read("devices.toml"))["device"]:
        openrgb = "OpenRGB 1.1" if f"{device['product_id']:04x}" in newer else "OpenRGB"
        apps = [a for a, part in (("OpenRazer", "openrazer"), (openrgb, "openrgb")) if part in device]
        cable = f"`1532:{device['wired_product_id']:04x}`" if "wired_product_id" in device else "none"
        row = (f"| `1532:{device['product_id']:04x}` | {cable} "
               f"| {device['tier']} | {', '.join(apps)} |")
        assert row.replace("|  |", "| |") in page.replace("|  |", "| |"), device["name"]


def test_openrazer_pin():
    openrazer = pin("integrations/openrazer/PIN")
    version, commit = openrazer["OPENRAZER_VERSION"], openrazer["OPENRAZER_COMMIT"]
    pkgbuild = read("packaging/arch/PKGBUILD")
    assert f"_openrazer_version={version}\n" in pkgbuild
    assert f"_openrazer_commit={commit}\n" in pkgbuild
    assert f"'{openrazer['OPENRAZER_SHA256']}'" in pkgbuild
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    assert f"%global openrazer_version {version}\n" in spec
    assert f"%global openrazer_commit {commit}\n" in spec
    # Debian's daemon wants its own version of the driver package, which can
    # trail the pin while the daemon is the same apart from its version.
    debian = openrazer["OPENRAZER_DEBIAN_DAEMON"]
    assert f"openrazer-driver-dkms (= {debian})" in read("packaging/debian/control")
    assert f"hyperflux-openrazer-driver-abi (= {version})" in read("packaging/debian/control")
    for script in ("postinst", "prerm"):
        assert version in read(f"packaging/debian/hyperflux-next-v2-openrazer-driver-dkms.{script}")
    assert f"openrazer={version}\n" in read("scripts/install-test.sh")


def test_openrgb_pin():
    openrgb = pin("integrations/openrgb/PIN")
    pkgbuild = read("packaging/arch/PKGBUILD")
    assert f"_openrgb_commit={openrgb['OPENRGB_QT6_COMMIT']}\n" in pkgbuild
    assert f"'{openrgb['OPENRGB_QT6_SHA256']}'" in pkgbuild
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    assert f"%global openrgb_commit {openrgb['OPENRGB_QT6_COMMIT']}\n" in spec


@pytest.mark.parametrize("name", ["openrazer", "openrgb"])
def test_fetch_keeps_other_directories(name, tmp_path):
    note = tmp_path / "note"
    note.write_text("mine")
    ran = subprocess.run(["sh", ROOT / f"integrations/{name}/fetch.sh", tmp_path], capture_output=True, text=True)
    assert ran.returncode == 1 and "not a tree this script made" in ran.stderr
    assert note.read_text() == "mine"


def test_openrgb_plugin_package():
    # Doctor looks for the plugin where the packages put it.
    plugin = re.search(r'OPENRGB_PLUGIN: &str = "(.+)";', read("crates/hfx-proto/src/paths.rs")).group(1)
    assert f"plugin={plugin}\n" in read("scripts/install-test.sh")
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    assert f"\n%{{_prefix}}{plugin.removeprefix('/usr')}\n" in spec
    # Full depends on it on Arch, whose plugin package takes any OpenRGB.
    # Elsewhere it's a recommendation, so an OpenRGB the plugin wasn't built
    # for can't keep Full out.
    pkgbuild = read("packaging/arch/PKGBUILD")
    full = pkgbuild.split("package_hyperflux-next-v2-full() {", 1)[1].split("\n}", 1)[0]
    assert '"hyperflux-next-v2-openrgb-plugin=$pkgver-$pkgrel"' in full
    control = read("packaging/debian/control").split("\nPackage: hyperflux-next-v2-full\n", 1)[1].split("\n\n", 1)[0]
    assert "\nRecommends: hyperflux-next-v2-openrgb-plugin (= ${source:Version})\n" in control
    assert "openrgb-plugin" not in control.split("\nRecommends:", 1)[0]
    # The plugin needs the OpenRGB series it was built for: Debian's 1.0, or a 1.1.
    rules = read("packaging/debian/rules")
    assert "OPENRGB_RANGE := openrgb (>= 1.0), openrgb (<< 1.1~)" in rules
    assert "OPENRGB_RANGE := openrgb (>= 1.1), openrgb (<< 1.2~)" in rules
    assert re.search(r"(?m)^Recommends:\s+hyperflux-next-v2-openrgb-plugin = %\{version\}-%\{release\}$", spec)
    assert re.search(r"(?m)^Requires:\s+\(openrgb >= 1\.1 with openrgb < 1\.2~\)$", spec)


def test_licence_in_every_package():
    # LICENSE is the GPL's text. Arch and RPM packages install it. Every .deb carries Debian's
    # copyright file instead, which points at the system's copy, as lintian wants.
    assert read("LICENSE").startswith("GNU GENERAL PUBLIC LICENSE\nVersion 2, June 1991\n")
    pkgbuild = read("packaging/arch/PKGBUILD")
    for name in re.search(r"(?ms)^pkgname=\((.*?)\)$", pkgbuild).group(1).split():
        body = pkgbuild.split(f"package_{name}() {{", 1)[1].split("\n}", 1)[0]
        assert '/usr/share/licenses/$pkgname" "$srcdir/$_srcdir/LICENSE"' in body, name
    sections = re.split(r"(?m)^%files ", read("packaging/rpm/hyperflux-next-v2.spec"))[1:]
    assert len(sections) == 5 and all(re.search(r"(?m)^%license LICENSE\b", s) for s in sections)
    copyright = r"(?s).*\nFiles: \*\n[^\n]*\nLicense: GPL-2.0-only\n.*/usr/share/common-licenses/GPL-2\."
    assert re.match(copyright, read("packaging/debian/copyright"))


# What the bridge and the keeper units share: notify with a watchdog,
# restarts, the stop after user sessions and the sandbox.
COMMON_UNIT = ("Type=notify", "NotifyAccess=main", "WatchdogSec=30s", "Group=hyperflux",
               "Restart=on-failure", "RestartSec=2s", "Before=systemd-user-sessions.service", "DevicePolicy=closed", "ProtectSystem=strict",
               "ProtectKernelTunables=yes", "RestrictAddressFamilies=AF_UNIX AF_NETLINK",
               "CapabilityBoundingSet=", "AmbientCapabilities=", "NoNewPrivileges=yes",
               "IPAddressDeny=any", "RemoveIPC=yes", "ProtectProc=invisible", "ProcSubset=pid",
               "UMask=0077", "SystemCallFilter=~@mount @privileged @resources",
               "Documentation=man:hyperfluxctl(1)")
UNBIND = [f"-/sys/bus/hid/drivers/{driver}/unbind"
          for driver in ("razeraccessory", "razerkbd", "razerkraken", "razermouse")]


def unit_has(unit, lines):
    for line in lines:
        assert re.search(rf"(?m)^{re.escape(line)}$", unit), line


def test_bridge_unit():
    unit = read("systemd/hyperflux-next-bridge.service")
    unit_has(unit, COMMON_UNIT + (
        "User=hyperflux-next", "SupplementaryGroups=hyperflux-next",
        "ExecStart=/usr/lib/hyperflux-next/hyperflux-next-bridge",
        "RuntimeDirectory=hyperflux-next", "RuntimeDirectoryMode=2750",
        "StateDirectory=hyperflux-next", "StateDirectoryMode=0700",
        "After=systemd-udevd.service", "DeviceAllow=char-hidraw rw",
        "Wants=hyperflux-next-keeper.service",
        "WantedBy=multi-user.target"))
    # The keeper's, not the bridge's.
    assert "DeviceAllow=/dev/uhid" not in unit and not any(path in unit for path in UNBIND)


def test_keeper_unit():
    unit = read("systemd/hyperflux-next-keeper.service")
    unit_has(unit, COMMON_UNIT + (
        "User=hyperflux-keeper", "SupplementaryGroups=hyperflux-keeper",
        "ExecStart=/usr/lib/hyperflux-next/hyperflux-next-keeper",
        "After=systemd-udevd.service hyperflux-next-bridge.service",
        "DeviceAllow=char-hidraw r", "DeviceAllow=/dev/uhid rw"))
    assert all(path in unit for path in UNBIND)
    # The bridge starts it, and the bridge's runtime directory is the bridge's.
    assert "[Install]" not in unit and "RuntimeDirectory" not in unit


def test_client_unit():
    # Our own proxy, from the bridge's directory, so SELinux treats it as
    # it treats the bridge (src/proxy.rs). Its output must not go into
    # the socket it gets as standard input.
    unit = read("systemd/hyperflux-next-client@.service")
    unit_has(unit, ("User=%i", "Group=hyperflux", "ExecStart=/usr/lib/hyperflux-next/hyperflux-next-proxy",
                    "StandardInput=socket", "StandardOutput=journal", "StandardError=journal",
                    "NoNewPrivileges=yes", "RestrictAddressFamilies=AF_UNIX", "ReadOnlyPaths=/run/hyperflux-next"))
    assert "systemd-socket-proxyd" not in unit
    # Requiring the bridge left the socket failed when the bridge couldn't start.
    assert "Requires=hyperflux-next-client@%i.socket\n" in unit


def test_client_socket():
    # A stopped bridge mustn't take the user's socket down with it.
    unit = read("systemd/hyperflux-next-client@.socket")
    unit_has(unit, ("Wants=hyperflux-next-bridge.service", "After=user-runtime-dir@%i.service hyperflux-next-bridge.service",
                    "ListenStream=/run/user/%i/hyperflux-next-bridge.sock", "SocketMode=0600", "SocketUser=%i"))
    assert not any(line.startswith("Requires=") for line in unit.splitlines())

def test_receiver_access():
    # Interface 0 is the bridge's to write and the keeper's to read,
    # interface 1 and /dev/uhid are the keeper's, and 4 is the bridge's.
    rules = read("udev/99-hyperflux-next.rules")
    for line in ('ATTRS{bInterfaceNumber}=="00", OWNER="hyperflux-next", GROUP="hyperflux-keeper", MODE="0640"',
                 'ATTRS{bInterfaceNumber}=="01", GROUP="hyperflux-keeper", MODE="0640"',
                 'ATTRS{bInterfaceNumber}=="04", GROUP="hyperflux-next", MODE="0660"'):
        assert f"\n{line}\n" in rules, line
    assert re.search(r'(?m)^KERNEL=="uhid".* GROUP="hyperflux-keeper", MODE="0660"', rules)
    access = read("integrations/openrazer/69-hyperflux-next-openrazer-access.rules")
    assert "chgrp hyperflux-keeper /sys%p/unbind" in access


def test_settings_access():
    # The rule gives away the node the program opens, and no other. Its
    # group is OpenRazer's, which the Makefile fills in.
    ways = re.findall(r"Way\(0x(\w{4}), 0x\w{4}, Connection::\w+, (\d), ", read("crates/hfx-bridge/src/cable.rs"))
    rules = read("udev/99-hyperflux-next-settings.rules")
    given = [(pid, interface) for pids, interface in
             re.findall(r'ATTRS\{idProduct\}=="([\w|]+)", GOTO="hyperflux_next_settings_(\d)"', rules)
             for pid in pids.split("|")]
    assert len(ways) == 4 and sorted(ways) == sorted(given)
    for interface in {i for _, i in given}:
        assert (f'LABEL="hyperflux_next_settings_{interface}"\n'
                f'ATTRS{{bInterfaceNumber}}=="0{interface}", GROUP="plugdev", MODE="0660"\n') in rules
    assert rules.count("MODE=") == 3


def test_project_urls():
    project, site = makefile_var("PROJECT_URL"), makefile_var("SITE_URL")
    assert f"url='{project}'" in read("packaging/arch/PKGBUILD")
    assert re.search(rf"(?m)^URL:\s+{re.escape(project)}$", read("packaging/rpm/hyperflux-next-v2.spec"))
    assert f"Homepage: {project}\n" in read("packaging/debian/control")
    for page in (ROOT / "docs/user").glob("install-*.md"):
        assert site in page.read_text(), page.name
        assert "github.io" not in page.read_text().replace(site, ""), page.name


# What each package takes over from: the hyperflux-next-* names of 2.x and
# of the 1:1.0.0 test build, and for Core the old receiver kernel modules.
# The hyperflux-next-* names are also provided, so nothing that asks for
# them breaks.
TAKES_OVER = {
    "linux": {"hyperflux-next-linux", "hyperflux-next-dkms", "hyperflux-v2-linux-dkms"},
    "openrazer-driver-dkms": {"hyperflux-next-openrazer-driver-dkms"},
    "full": {"hyperflux-next-full"},
}


def provided(old):
    return {name for name in old if name.startswith("hyperflux-next-")}


def names(relations):
    """Package names without quotes and version constraints."""
    return {re.split(r"[\s=<>(]", r.strip().strip("'\""), maxsplit=1)[0] for r in relations if r.strip()}



def test_site_page():
    project, site = makefile_var("PROJECT_URL"), makefile_var("SITE_URL")
    page = subprocess.run([sys.executable, "-I", "scripts/site-page.py", "9.9.9", site, project], cwd=ROOT,
                          capture_output=True, text=True, check=True).stdout
    assert "Version 9.9.9," in page
    hardware = read("docs/user/hardware.md")
    rows = re.findall(r"(?m)^\| ([^|]+?) \| (?:mouse|keyboard) \| `1532:\w{4}` \| `1532:\w{4}` \| (\w+) \|", hardware)
    assert rows
    for name, tier in rows:
        assert (f"<td>{name}</td>" in page) == (tier != "listed"), name
    for target in {line.split()[0] for line in read("packaging/releases").splitlines()
                   if line.strip() and not line.startswith("#")}:
        assert {"arch": "Arch Linux", "ubuntu": "Ubuntu", "debian": "Debian", "fedora": "Fedora",
                "opensuse": "openSUSE"}[target] in page, target
    # Every link into the repository names a file it has.
    for path in re.findall(rf'{re.escape(project)}/blob/main/([^"#]+)', page):
        assert (ROOT / path).is_file(), path
    # Every file the page loads is in packaging/site and on the site.
    assemble = read("scripts/repo-assemble.sh")
    files = re.findall(r'url\("(fonts/[^"]+)"\)', page)
    files += re.findall(rf'(?:href|content)="(?:{re.escape(site)}/)?([\w/.-]+\.(?:woff2|ico|svg|png))"', page)
    assert {"icon.svg", "favicon.ico", "apple-touch-icon.png", "preview.png"} <= set(files)
    for name in files:
        assert (ROOT / "packaging/site" / name).is_file(), name
        assert f"packaging/site/{name}" in assemble, name
    assert (ROOT / "packaging/site/fonts/OFL.txt").is_file()
    assert "github.io" not in page.replace(site, "")


def test_site_openrgb():
    # The front page and the README say by hand which OpenRGB the plugin is
    # for and where Full leaves it out. Both follow the list in
    # limitations.md.
    openrgb = pin("integrations/openrgb/PIN")
    qt6, qt5 = openrgb["OPENRGB_QT6_VERSION"], openrgb["OPENRGB_QT5_VERSION"]
    found = re.findall(r"(?m)^- (Arch|Debian|Ubuntu|Fedora|openSUSE): (.*(?:\n  .*)*)",
                       read("docs/user/limitations.md"))
    listed = {name: " ".join(text.split()) for name, text in found}
    assert list(listed) == ["Arch", "Debian", "Ubuntu", "Fedora", "openSUSE"]
    assert f"own OpenRGB {qt6}" in listed["Arch"] and f"own OpenRGB {qt5}" in listed["Debian"]
    separate = [n for n, text in listed.items() if "separate `hyperflux-next-v2-openrgb-plugin`" in text]
    none = [n for n, text in listed.items() if text == "none."]
    with_full = [n for n in listed if n not in separate + none]

    page = " ".join(re.sub(r"<[^>]+>", "", read("packaging/site/index.html")).split())
    assert f"for OpenRGB {qt6} (and Debian's {qt5})" in page
    said = re.search(r"On (.+?) the OpenRGB plugin is a separate package\. (\w+) has none\.", page)
    assert said and said.group(1).split(" and ") == separate and [said.group(2)] == none

    readme = " ".join(read("README.md").split())
    assert f"on {' and '.join(with_full)} to OpenRGB as well" in readme
    assert (f"On {' and '.join(separate)} the OpenRGB plugin is a separate package, "
            f"for OpenRGB {qt6} from openrgb.org, and {' and '.join(none)} has none.") in readme

    # test_openrgb_plugin_package checks how Full brings the plugin. Only
    # Fedora builds one in the RPM spec, which leaves openSUSE without.
    assert with_full == ["Arch", "Debian"] and none == ["openSUSE"]
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    assert "%if 0%{?fedora}\n%package openrgb-plugin\n" in spec


def test_arch_old_names():
    pkgbuild = read("packaging/arch/PKGBUILD")
    for part, old in TAKES_OVER.items():
        body = pkgbuild.split(f"package_hyperflux-next-v2-{part}() {{", 1)[1].split("\n}", 1)[0]
        arrays = {key: names(re.findall(r"'[^']*'|\"[^\"]*\"", value))
                  for key, value in re.findall(r"(?ms)^  (\w+)=\((.*?)\)$", body)}
        assert old <= arrays["conflicts"] and old <= arrays["replaces"], part
        assert provided(old) <= arrays["provides"], part


def test_debian_old_names():
    stanzas = read("packaging/debian/control").split("\n\n")
    for part, old in TAKES_OVER.items():
        stanza = next(s for s in stanzas if s.startswith(f"Package: hyperflux-next-v2-{part}\n"))
        # Continuation lines start with a space.
        fields = dict(re.findall(r"(?m)^(\w+): (.*(?:\n .*)*)", stanza))
        relations = {key: names(fields.get(key, "").split(",")) for key in ("Conflicts", "Replaces", "Provides")}
        assert old <= relations["Conflicts"] and old <= relations["Replaces"], part
        assert provided(old) <= relations["Provides"], part


def test_rpm_libexec():
    # SELinux runs a service unconfined only from a bin_t program, and
    # /usr/lib is lib_t (Makefile, LIBEXECDIR).
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    assert "LIBEXECDIR=%{_libexecdir}/hyperflux-next" in spec
    for program in ("hyperflux-next-bridge", "hyperflux-next-keeper", "hyperflux-next-proxy"):
        assert re.search(rf"(?m)^%{{_libexecdir}}/hyperflux-next/{program}$", spec), program
    assert "%{_prefix}/lib/hyperflux-next" not in spec


def test_rpm_module_requirements():
    # openSUSE makes each module in a modules-load.d file a requirement.
    # Nothing provides the ones DKMS builds, and kernel-default-base, which
    # lacks uhid, would bring in a second kernel for it.
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    exclude = re.search(r"(?m)^%global __requires_exclude (.+)$", spec).group(1).replace("\\\\", "\\")
    for conf in ("integrations/openrazer/hyperflux-next-openrazer.modules-load.conf",
                 "packaging/files/hyperflux-next.modules-load"):
        for module in re.findall(r"(?m)^(\w+)$", read(conf)):
            dropped = re.search(exclude, f"(kmod({module}.ko) if kernel)") is not None
            assert dropped, module


def test_rpm_driver_update():
    # The DKMS version is OpenRazer's, not ours. An update, or a switch from
    # OpenRazer's own package, has to drop the old build before adding the new
    # sources, and only after the old package's %preun: in %posttrans.
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    scripts = {name: spec.split(f"\n%{name} openrazer-driver-dkms\n", 1)[1].split("\n%", 1)[0]
               for name in ("post", "posttrans")}
    assert "dkms " not in scripts["post"]
    steps = [scripts["posttrans"].index(f"dkms {step} -m openrazer-driver -v %{{openrazer_version}}")
             for step in ("remove", "add", "build")]
    assert steps == sorted(steps)


def test_apt_sources():
    # Each release has a sources file of its own, and the guide names it.
    guide = read("docs/user/install-apt.md")
    listed = [line.split() for line in read("packaging/releases").splitlines()
              if line.strip() and not line.startswith("#")]
    for target, _, suite in listed:
        assert suite == "-" or f"{target}/{suite}.sources" in guide, suite


def test_rpm_old_names():
    spec = read("packaging/rpm/hyperflux-next-v2.spec")
    epoch, version = re.search(r"(?m)^%global old_names (\d+):(\S+)$", spec).groups()
    # Above every build of the old names: 2.x (no epoch) and 1:1.0.0-*.
    assert (int(epoch), [int(n) for n in version.split(".")]) > (1, [1, 0, 0])
    for part, old in TAKES_OVER.items():
        section = spec.split(f"\n%package {part}\n", 1)[1].split("\n%description", 1)[0]
        tags = re.findall(r"(?m)^(Provides|Obsoletes):\s+(\S+) (\S+) (\S+)$", section)
        obsoletes = {name: f"{op} {evr}" for tag, name, op, evr in tags if tag == "Obsoletes"}
        provides = {name: f"{op} {evr}" for tag, name, op, evr in tags if tag == "Provides"}
        # Obsoleted below the bound and provided at it: no package
        # obsoletes itself.
        assert all(obsoletes.get(name) == "< %{old_names}" for name in old), part
        assert all(provides.get(name) == "= %{old_names}" for name in provided(old)), part


def test_udev_attrs_match_one_device():
    # udev matches every ATTRS key of one rule against the same parent
    # device. The ids are attributes of the USB device and the interface
    # number of its interface, so a rule that asks for both matches nothing.
    device = {"idVendor", "idProduct", "serial", "manufacturer", "product"}
    interface = {"bInterfaceNumber", "bInterfaceClass", "bInterfaceSubClass", "bInterfaceProtocol"}
    files = [ROOT / "udev/99-hyperflux-next.rules", *sorted((ROOT / "integrations").glob("*/*.rules"))]
    for path in files:
        for rule in path.read_text().replace("\\\n", " ").splitlines():
            keys = set(re.findall(r"\bATTRS\{(\w+)\}", rule))
            assert not (keys & device and keys & interface), f"{path.name}: {rule}"


def test_install_script():
    script = read("packaging/install.sh")
    key = ROOT / "packaging/keys/hyperflux-next-repository-key.asc"
    pinned = re.search(r"(?m)^KEY_SHA256=(\w+)$", script).group(1)
    assert pinned == hashlib.sha256(key.read_bytes()).hexdigest(), "install.sh pins another key file"
    assert f"SITE={makefile_var('SITE_URL')}\n" in script
    # The releases come from the site's copy of packaging/releases, and
    # install.sh says them as the site's page does.
    assert not re.search(r"(?m)^(UBUNTU|DEBIAN|FEDORA)_\w+=", script)
    functions = "\n".join(re.findall(r"(?ms)^(?:listed|supported)\(\) \{.*?^\}$", script))
    with tempfile.TemporaryDirectory() as tmp:
        shutil.copy(ROOT / "packaging/releases", Path(tmp) / "releases")
        said = subprocess.run(["sh", "-c", f"{functions}\ntmp={tmp}; supported"],
                              capture_output=True, text=True, check=True).stdout
    names = subprocess.run([sys.executable, "-I", ROOT / "scripts/releases.py", "names"],
                           capture_output=True, text=True, check=True).stdout.strip()
    assert said == names
    if shutil.which("gpg"):
        listing = subprocess.run(["gpg", "--batch", "--with-colons", "--show-keys", key],
                                 capture_output=True, text=True, check=True).stdout
        primary = re.search(r"(?m)^fpr:+(\w{40}):", listing).group(1)
        assert f"KEY_FPR={primary}\n" in script
