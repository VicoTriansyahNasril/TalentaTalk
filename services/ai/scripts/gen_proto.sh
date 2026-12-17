#!/usr/bin/env bash
# Regenerates Python gRPC stubs from contracts/proto into src/talentatalk_ai/proto.
set -euo pipefail
cd "$(dirname "$0")/.."
PROTO_ROOT=../../contracts/proto
OUT=src/talentatalk_ai/proto
rm -rf "$OUT" && mkdir -p "$OUT"
uv run python -m grpc_tools.protoc -I "$PROTO_ROOT" \
  --python_out="$OUT" --pyi_out="$OUT" --grpc_python_out="$OUT" \
  "$PROTO_ROOT"/ai/v1/*.proto
# Make generated imports package-relative.
find "$OUT" -name '*.py' -o -name '*.pyi' | xargs sed -i.bak -E 's/^from ai\.v1 import/from talentatalk_ai.proto.ai.v1 import/'
find "$OUT" -name '*.bak' -delete
touch "$OUT/__init__.py" "$OUT/ai/__init__.py" "$OUT/ai/v1/__init__.py"
echo "generated into $OUT"
