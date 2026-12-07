FROM docker.io/library/archlinux:base-devel@sha256:25f10772416c8021a1a6bbdc2598c76b71645cc405335b52c02d13bdf37059a3
RUN pacman -Syu --noconfirm --needed git namcap && pacman -Scc --noconfirm \
    && useradd --create-home builder
