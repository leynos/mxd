#!/usr/bin/env bash
# Verify the pgtestkit setup binary and pg_worker match the locked release.
#
# Usage: verify-pgtestkit-tools.sh EXPECTED_VERSION CHECKSUMS_FILE [--warm]
#
# `pg_worker` has no version query, so the check hashes the selected binaries
# and compares them with the SHA-256 digests of the official release archives
# for the host target. The version recorded in the checksum manifest must also
# match EXPECTED_VERSION, which the Makefile derives from Cargo.lock.
set -euo pipefail

die() {
  printf '%s\n' "$*" >&2
  exit 1
}

sha256_file() {
  local path=$1
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$path" | awk '{print $1}'
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 "$path" | awk '{print $1}'
  else
    die "cannot verify pgtestkit checksums: sha256sum or shasum is required"
  fi
}

host_target() {
  local os arch
  os=$(uname -s)
  arch=$(uname -m)
  case "$os:$arch" in
    Linux:x86_64 | Linux:amd64)
      printf '%s' 'x86_64-unknown-linux-gnu'
      ;;
    Linux:aarch64 | Linux:arm64)
      printf '%s' 'aarch64-unknown-linux-gnu'
      ;;
    Darwin:arm64)
      printf '%s' 'aarch64-apple-darwin'
      ;;
    Darwin:x86_64)
      printf '%s' 'x86_64-apple-darwin'
      ;;
    MINGW*:x86_64 | MSYS*:x86_64 | CYGWIN*:x86_64)
      printf '%s' 'x86_64-pc-windows-msvc'
      ;;
    *)
      return 1
      ;;
  esac
}

# Print the pinned manifest version, worker digest, and setup digest for target.
# Arguments: manifest_path target
read_manifest_entry() {
  local manifest=$1 target=$2
  local version='' worker_hash='' setup_hash='' found_target=''
  local key first second extra
  while read -r key first second extra || [ -n "${key:-}" ]; do
    case "${key:-}" in
      '' | '#'*) continue ;;
      version)
        [ -z "$version" ] || die "pgtestkit release checksums repeat the version line: $manifest"
        if [ -z "${first:-}" ] || [ -n "${second:-}" ] || [ -n "${extra:-}" ]; then
          die "malformed pgtestkit release checksums version line: $manifest"
        fi
        version=$first
        ;;
      *)
        if [ -z "${first:-}" ] || [ -z "${second:-}" ] || [ -n "${extra:-}" ]; then
          die "malformed pgtestkit release checksums line: $key $first $second $extra"
        fi
        [[ "$first" =~ ^[0-9a-f]{64}$ ]] \
          || die "pgtestkit release checksums have an invalid worker digest for $key: $manifest"
        [[ "$second" =~ ^[0-9a-f]{64}$ ]] \
          || die "pgtestkit release checksums have an invalid setup digest for $key: $manifest"
        if [ "$key" = "$target" ]; then
          [ -z "$found_target" ] || die "pgtestkit release checksums repeat target $target: $manifest"
          worker_hash=$first
          setup_hash=$second
          found_target=1
        fi
        ;;
    esac
  done < "$manifest"
  [ -n "$version" ] || die "pgtestkit release checksums have no version line: $manifest"
  printf '%s\n%s\n%s\n' "$version" "$worker_hash" "$setup_hash"
}

# Root setup drops privileges. Keep this stage alive until setup finishes.
# Inputs have already passed the source digest checks in main.
stage_worker_for_setup() (
  local worker=$1 worker_hash=$2 setup=$3 expected=$4 stage
  stage=$(mktemp -d "/var/tmp/mxd-pgtestkit-$expected.XXXXXXXX")
  trap 'rm -f "$stage/pg_worker"; rmdir "$stage"' EXIT
  install -m 755 "$worker" "$stage/pg_worker"
  [ "$(sha256_file "$stage/pg_worker")" = "$worker_hash" ] \
    || die "staged pg_worker does not match the pinned checksum"
  chmod 755 "$stage"
  PG_EMBEDDED_WORKER="$stage/pg_worker" "$setup"
)

main() {
  expected=${1:-}
  manifest=${2:-}

  [ -n "$expected" ] || die "pgtestkit is missing from Cargo.lock"
  if [ -z "$manifest" ] || [ ! -f "$manifest" ]; then
    die "pgtestkit release checksums file not found: ${manifest:-<unset>}"
  fi

  if [ -n "${PGTESTKIT_BIN:-}" ]; then
    setup=$PGTESTKIT_BIN/pgtestkit
  else
    setup=$(command -v pgtestkit 2>/dev/null || true)
  fi
  [ -n "$setup" ] || die "pgtestkit not found; run: cargo binstall pgtestkit@$expected"

  if [ "${PG_EMBEDDED_WORKER+x}" = x ]; then
    worker=$PG_EMBEDDED_WORKER
    [ -n "$worker" ] \
      || die "PG_EMBEDDED_WORKER is set but empty; point it at a verified pg_worker or unset it"
  else
    worker=$(command -v pg_worker 2>/dev/null || true)
    [ -n "$worker" ] || die "pg_worker not found; run: cargo binstall pgtestkit@$expected"
  fi
  [ -x "$worker" ] \
    || die "pg_worker not executable at $worker; run: cargo binstall pgtestkit@$expected"

  target=$(host_target) \
    || die "no pinned pgtestkit release checksums for host $(uname -s) $(uname -m)"

  entry=$(read_manifest_entry "$manifest" "$target")
  manifest_version=$(printf '%s\n' "$entry" | sed -n '1p')
  worker_hash=$(printf '%s\n' "$entry" | sed -n '2p')
  setup_hash=$(printf '%s\n' "$entry" | sed -n '3p')

  [ "$manifest_version" = "$expected" ] \
    || die "pgtestkit release checksums are for version '$manifest_version', but Cargo.lock requires pgtestkit $expected"
  if [ -z "$worker_hash" ] || [ -z "$setup_hash" ]; then
    die "pgtestkit release checksums have no entry for target $target: $manifest"
  fi

  setup_digest=$(sha256_file "$setup")
  [ "$setup_digest" = "$setup_hash" ] \
    || die "pgtestkit at $setup does not match the pinned $target release checksum; run: cargo binstall pgtestkit@$expected"

  worker_digest=$(sha256_file "$worker")
  [ "$worker_digest" = "$worker_hash" ] \
    || die "pg_worker at $worker does not match the pinned $target release checksum; run: cargo binstall pgtestkit@$expected"

  actual=$("$setup" --version 2>/dev/null || true)
  [ "$actual" = "pgtestkit $expected" ] \
    || die "pgtestkit version mismatch: Cargo.lock requires pgtestkit $expected, found '$actual'; run: cargo binstall pgtestkit@$expected"

  # Keep setup and worker selection in the same process as verification.
  if [ "${3:-}" = --warm ]; then
    case "$worker" in
      /*) ;;
      *) worker=$PWD/$worker ;;
    esac
    # Root's installation may be under /root. The setup worker runs as nobody.
    if [ "$EUID" -eq 0 ]; then
      stage_worker_for_setup "$worker" "$worker_hash" "$setup" "$expected"
      exit 0
    fi
    export PG_EMBEDDED_WORKER=$worker
    exec "$setup"
  fi
}

# Sourcing exposes the staging unit for failure-injection tests only.
if [ "${BASH_SOURCE[0]}" = "$0" ]; then
  main "$@"
fi
