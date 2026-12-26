# Not pinned by digest like the other images: registry.opensuse.org keeps
# only the newest Tumbleweed snapshots, so a pinned digest stops resolving
# within days, and a release built later from its tag would fail. The image
# can also be a snapshot ahead of the mirror. dup makes the two one snapshot:
# rpm-build from an older one, next to the image's own rpm, crashed rpmspec.
FROM registry.opensuse.org/opensuse/tumbleweed:latest
RUN zypper --non-interactive dup --no-recommends \
    && zypper --non-interactive install --no-recommends curl git gzip rpm-build rpmlint tar && zypper clean --all
