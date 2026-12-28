#!/bin/sh
# Publish only the fingerprint produced after all trybuild fixtures pass.
set -eu

receipt() {
    value=$(sed -n 's/^MXD_UI_READY=\([0-9a-f]\{16\}\)$/\1/p' "$1")
    if [ "${#value}" -ne 16 ]; then
        echo 'Missing UI warm-up evidence. Run make test-rstest-bdd-ui.' >&2
        exit 1
    fi
    printf '%s\n' "$value"
}

if [ "${1-}" = receipt ]; then
    receipt "$2"
    exit 0
fi

: "${NEXTEST_ENV:?}" "${NEXTEST_RUN_ID:?}"
export CARGO_NET_OFFLINE=true
if [ -n "${MXD_UI_RUN-}" ] && [ -f "$MXD_UI_RUN" ]; then
    # A Make invocation owns this log until the timed command returns.
    run=$MXD_UI_RUN
    ready=$(receipt "$run")
    if [ "$ready" != "${NESTED_BUILDS_PREPARED-}" ]; then
        echo 'UI warm-up receipt does not match this run. Run make test-rstest-bdd-ui.' >&2
        exit 1
    fi
else
    log=$(mktemp)
    trap 'rm -f "$log"' EXIT
    run=$NEXTEST_RUN_ID
    make prepare-rstest-bdd-ui GATE_RUSTFLAGS= UI_RUN="$run" >"$log" || {
        cat "$log" >&2
        exit 1
    }
    cat "$log" >&2
    ready=$(receipt "$log")
fi
printf 'CARGO_NET_OFFLINE=true\nMXD_UI_RUN=%s\nNESTED_BUILDS_PREPARED=%s\nMXD_UI_SESSION=%s\n' \
    "$run" "$ready" "$NEXTEST_RUN_ID" >>"$NEXTEST_ENV"
