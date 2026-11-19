#!/bin/sh
# Kept for old instructions: the site (both simulators and the index) is built by ../build.sh.
exec sh "$(dirname "$0")/../build.sh" "$@"
