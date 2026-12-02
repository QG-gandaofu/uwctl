#!/bin/sh
# Builds the uwec module for the running kernel with DKMS, installs it, and
# makes it load at boot.
#   sudo ./install.sh
# Needs the headers of the running kernel (Arch: linux-headers, or
# linux-lts-headers / linux-zen-headers for those kernels) and dkms.
#   pacman -S --needed linux-headers dkms
# Undo: sudo dkms remove uwec/<version> --all && sudo rm /etc/modules-load.d/uwec.conf
set -eu

here=$(cd "$(dirname "$0")" && pwd)
version=$(sed -n 's/^version = "\(.*\)"$/\1/p' "$here/../Cargo.toml")
release=$(uname -r)
src="/usr/src/uwec-$version"

if [ "$(id -u)" -ne 0 ]; then
	echo "run as root: sudo $0" >&2
	exit 1
fi
if [ -z "$version" ]; then
	echo "cannot find the version in $here/../Cargo.toml" >&2
	exit 1
fi
if [ ! -d "/lib/modules/$release/build" ]; then
	echo "no headers for kernel $release: install them first (Arch: linux-headers)" >&2
	exit 1
fi
if ! command -v dkms >/dev/null 2>&1; then
	echo "dkms is missing: pacman -S dkms" >&2
	exit 1
fi

rm -rf "$src"
mkdir -p "$src"
cp "$here/uwec.c" "$here/uwec_ioctl.h" "$here/Makefile" "$src/"
sed "s/^PACKAGE_VERSION=.*/PACKAGE_VERSION=\"$version\"/" "$here/dkms.conf" > "$src/dkms.conf"

if ! dkms status -m uwec -v "$version" 2>/dev/null | grep -q uwec; then
	dkms add "$src"
fi
dkms build uwec/$version
dkms install uwec/$version

echo uwec > /etc/modules-load.d/uwec.conf
modprobe uwec

echo
ls -l /dev/uwec
dmesg 2>/dev/null | grep 'uwec:' | tail -n 2
