#!/bin/sh
set -eu

# Runs offline at install time: unpacks the release, which is one program and
# its licences.
[ -f tuna-passwords.tar.gz ] || { echo "missing extra-data: tuna-passwords.tar.gz" >&2; exit 1; }

rm -rf tuna-passwords
# --no-same-owner: a system-wide install runs this as root with every capability
# dropped, so restoring recorded owners would fail.
bsdtar --no-same-owner -xf tuna-passwords.tar.gz
[ -x tuna-passwords/tuna-passwords ] || { echo "tuna-passwords missing after unpack" >&2; exit 1; }

rm -f tuna-passwords.tar.gz
