#!/usr/bin/env bash
# Stream one binstall invocation through this filter under pipefail. Only the
# bounded tool name, strategy and duration may enter the job summary.
set -euo pipefail

case "$1" in
    cargo-nextest|cargo-audit|pgtestkit) tool=$1 ;;
    *) echo "Unknown installer label" >&2; exit 64 ;;
esac

SECONDS=0
strategy=unknown
while IFS= read -r line || [[ -n "$line" ]]; do
    printf '%s\n' "$line"
    case "$line" in
        *'will be installed from source (with cargo)'*) strategy=source ;;
        *'Installing binaries...'*) strategy=binary ;;
    esac
done

if [[ -n "${GITHUB_STEP_SUMMARY:-}" ]]; then
    printf 'Tool %s used strategy %s and ran for %d s.\n' "$tool" "$strategy" "$SECONDS" >> "$GITHUB_STEP_SUMMARY"
fi
