#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"

if command -v wiki >/dev/null 2>&1; then
  exec wiki --path "$ROOT/wiki" mcp
fi
if [[ -x "$ROOT/target/debug/wiki" ]]; then
  exec "$ROOT/target/debug/wiki" --path "$ROOT/wiki" mcp
fi
if [[ -x "$ROOT/target/release/wiki" ]]; then
  exec "$ROOT/target/release/wiki" --path "$ROOT/wiki" mcp
fi
exec cargo run --quiet --manifest-path "$ROOT/Cargo.toml" -- --path "$ROOT/wiki" mcp
