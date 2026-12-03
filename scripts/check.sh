#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."

echo "== cargo fmt"
cargo fmt --all -- --check

echo "== cargo clippy"
cargo clippy --workspace --all-targets --locked -- -D warnings

echo "== cargo test"
if [ -z "${TEST_DATABASE_URL:-}" ] || [ -z "${TEST_REDIS_URL:-}" ]; then
  echo "TEST_DATABASE_URL ou TEST_REDIS_URL absent : les tests d'intégration seront ignorés" >&2
fi
cargo test --workspace --locked

echo "== cargo deny"
if command -v cargo-deny >/dev/null 2>&1; then
  cargo deny check
else
  echo "cargo-deny absent : étape ignorée (cargo install cargo-deny)" >&2
fi

echo "== front"
(cd web && npm ci --no-audit --no-fund && npm run check && npm test && npm run build)

echo "OK"
