#!/usr/bin/env bash
# Downloads the model files that are too large to keep in the repository.
# Safe to run again: a file that is already here and intact is left alone.
set -euo pipefail

cd "$(dirname "$0")/../src-tauri/resources"

checksum() {
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum "$1" | cut -d' ' -f1
  else
    shasum -a 256 "$1" | cut -d' ' -f1
  fi
}

fetch() {
  local name="$1" url="$2" want="$3"
  local have=""
  if [ -f "$name" ]; then
    have="$(checksum "$name")"
  fi
  if [ "$have" = "$want" ]; then
    echo "$name is already here."
    return
  fi
  echo "Downloading $name ..."
  curl --fail --location --silent --show-error --output "$name.part" "$url"
  have="$(checksum "$name.part")"
  if [ "$have" != "$want" ]; then
    echo "$name did not download correctly (its checksum is wrong)." >&2
    exit 1
  fi
  mv "$name.part" "$name"
  echo "$name is ready."
}

fetch u2net.onnx \
  https://github.com/danielgatis/rembg/releases/download/v0.0.0/u2net.onnx \
  8d10d2f3bb75ae3b6d527c77944fc5e7dcd94b29809d47a739a7a728a912b491
