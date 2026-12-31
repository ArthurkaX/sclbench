#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")" && pwd)"
OUT="${1:?usage: build.sh OUT}"
mkdir -p "$OUT"

dotnet build "$ROOT/s7tia.csproj" -c Release -o "$OUT"
echo "Built: $OUT/s7tia.exe"
