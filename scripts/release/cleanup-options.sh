#!/usr/bin/env bash

DEFAULT_BRANCH="${KATANA_DEFAULT_BRANCH:-master}"
REMOTE_NAME="${KATANA_REMOTE:-origin}"
TARGET_VERSION="${KATANA_RELEASE_VERSION:-}"
apply_changes=0
skip_pull=0

usage() {
  cat <<'EOF'
Usage: scripts/release/cleanup-after-release.sh [options]

Options:
  --default-branch <name>   Branch name to switch to before cleanup (default: master).
  --remote <name>           Git remote to inspect and clean (default: origin).
  --version <vX.Y.Z>        Verify the GitHub Release exists before cleanup.
  --apply                   Execute deletion (omit for dry-run).
  --skip-pull               Skip pull --ff-only (for offline/manual testing).
  --help                    Show this help.
EOF
}

while [[ $# -gt 0 ]]; do
  case "$1" in
    --default-branch)
      DEFAULT_BRANCH="$2"
      shift 2
      ;;
    --remote)
      REMOTE_NAME="$2"
      shift 2
      ;;
    --version)
      TARGET_VERSION="$2"
      shift 2
      ;;
    --apply)
      apply_changes=1
      shift
      ;;
    --skip-pull)
      skip_pull=1
      shift
      ;;
    --help)
      usage
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      usage
      exit 1
      ;;
  esac
done
