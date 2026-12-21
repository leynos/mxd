#!/usr/bin/env sh
# Validate the pgtestkit binary cache and warm installation after warm-up.
#
# A cache entry pgtestkit will trust has both the `.complete` marker and a
# `bin/` directory. Older extractors could write that shape while skipping tar
# hard links, leaving `share/timezone/UTC` and `UCT` missing. The warm-up must
# not accept that state: the tests would then fail when Diesel connects with
# `SET TIME ZONE 'UTC'`.
#
# With --repair, a missing or dangling `UTC` alias is repaired from an existing `UCT` entry,
# preserving the old warm-up repair. If `UTC` still cannot be resolved, fail
# with the exact removal command instead of letting the tests discover the
# incomplete entry later.
#
# Usage: verify-pgtestkit-cache.sh [--repair] CACHE_DIR INSTALL_DIR

set -eu

mode=verify
if [ "${1:-}" = --repair ]; then
    mode=repair
    shift
fi
if [ "$#" -ne 2 ]; then
    echo "usage: $0 [--repair] CACHE_DIR INSTALL_DIR" >&2
    exit 2
fi

cache_root=$1
install_root=$2
status=0

repair_utc_alias() {
    root=$1
    if [ ! -d "$root" ]; then
        echo "pgtestkit warm-up did not create $root" >&2
        return 1
    fi
    # `-H` follows a symbolic link on the command line, so a cache or warm
    # installation reached through a symlink is still scanned.
    find -H "$root" -path '*/share/timezone/UCT' -exec sh -c '
        status=0
        for uct do
            # A dangling UCT cannot back a working UTC alias.
            [ -e "$uct" ] || continue
            utc=${uct%UCT}UTC
            [ -e "$utc" ] && continue
            rm -f "$utc"
            ln -s UCT "$utc" || status=1
        done
        exit "$status"
    ' sh {} + || return 1
    return 0
}

verify_root() {
    root=$1
    kind=$2
    found=0
    for entry in "$root"/*; do
        [ -d "$entry" ] || continue
        if [ "$kind" = cache ]; then
            if [ ! -e "$entry/.complete" ] || [ ! -d "$entry/bin" ]; then
                continue
            fi
        else
            if [ ! -d "$entry/bin" ]; then
                continue
            fi
        fi
        found=1
        if [ ! -f "$entry/share/timezone/UTC" ]; then
            echo "pgtestkit $kind entry $entry has no usable share/timezone/UTC." >&2
            echo "Remove the incomplete entry and re-run make warm-postgres:" >&2
            echo "  rm -rf '$entry'" >&2
            return 1
        fi
    done
    if [ "$found" -eq 0 ]; then
        echo "pgtestkit $kind root $root has no complete version entry." >&2
        if [ "$kind" = cache ]; then
            echo "Remove any partial cache entries and re-run make warm-postgres." >&2
        else
            echo "Remove $root and re-run make warm-postgres." >&2
        fi
        return 1
    fi
    return 0
}

if [ "$mode" = repair ]; then
    repair_utc_alias "$cache_root" || status=1
    repair_utc_alias "$install_root" || status=1
    exit "$status"
fi
verify_root "$cache_root" cache || status=1
verify_root "$install_root" install || status=1
exit "$status"
