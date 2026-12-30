#!/bin/sh
# What compare-setup.sh needs on Fedora 45.
set -eu
dnf -y --setopt=install_weak_deps=False install \
  gnome-initial-setup fedora-third-party sway grim wtype dbus-daemon procps-ng \
  python3-gobject python3-pillow python3-numpy glibc-langpack-en glibc-langpack-de \
  adwaita-icon-theme adwaita-sans-fonts gsettings-desktop-schemas xkeyboard-config \
  libxkbcommon libwayland-client fontconfig vulkan-loader mesa-vulkan-drivers mesa-dri-drivers
