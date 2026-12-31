#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
HOST="${1:-auto}"
shift || true

run_wiki() {
  if command -v wiki >/dev/null 2>&1; then
    wiki --path "$ROOT/wiki" hook --host "$HOST" "$@"
    return
  fi
  if [[ -x "$ROOT/target/debug/wiki" ]]; then
    "$ROOT/target/debug/wiki" --path "$ROOT/wiki" hook --host "$HOST" "$@"
    return
  fi
  if [[ -x "$ROOT/target/release/wiki" ]]; then
    "$ROOT/target/release/wiki" --path "$ROOT/wiki" hook --host "$HOST" "$@"
    return
  fi
  cargo run --quiet --manifest-path "$ROOT/Cargo.toml" -- --path "$ROOT/wiki" hook --host "$HOST" "$@"
}

run_wiki "$@"
