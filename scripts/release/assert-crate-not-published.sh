#!/usr/bin/env bash
set -euo pipefail

version="${1:?version is required}"
package="${2:-katana-ast-lint}"
exec python3 "$(dirname "$0")/crate_index.py" "$package" "$version"
