#!/usr/bin/env bash
set -euo pipefail

if ! command -v git >/dev/null 2>&1; then
  echo "git is required for issue/dependency contract checks." >&2
  exit 1
fi

DEFAULT_BRANCH="${KATANA_DEFAULT_BRANCH:-master}"
ORIGIN_REF="$(git for-each-ref --format='%(symref)' refs/remotes/origin/HEAD)"
if [[ -n "$ORIGIN_REF" ]]; then
  DEFAULT_BRANCH="${ORIGIN_REF#refs/remotes/origin/}"
fi

current_branch="$(git rev-parse --abbrev-ref HEAD)"
if [[ "$current_branch" == "$DEFAULT_BRANCH" || "$current_branch" == "HEAD" || -z "$current_branch" ]]; then
  exit 0
fi

upstream="$(git for-each-ref --format='%(upstream)' "refs/heads/${current_branch}")"
base_ref="${upstream:-refs/remotes/origin/${DEFAULT_BRANCH}}"
git rev-parse --verify "${base_ref}^{commit}" >/dev/null
range="${base_ref}..${current_branch}"
commits="$(git rev-list --no-merges "$range")"
commits_without_issue=()
while IFS= read -r commit; do
  [[ -n "$commit" ]] || continue
  message="$(git log -n 1 --format=%B "$commit")"
  if ! grep -Eq "#[0-9]+" <<< "$message"; then
    commits_without_issue+=("$(git rev-parse --short "$commit")")
  fi
done <<< "$commits"

if (( ${#commits_without_issue[@]} > 0 )); then
  echo "The following commits do not contain an issue reference (e.g. #12):" >&2
  printf '  - %s\n' "${commits_without_issue[@]}" >&2
  exit 1
fi

changed_files="$(git diff --name-only "$range")"

has_manifest_update=false
has_lock_update=false
has_evidence_update=false

while IFS= read -r file; do
  case "$file" in
    Cargo.toml|*/Cargo.toml)
      has_manifest_update=true
      ;;
    Cargo.lock|*/Cargo.lock)
      has_lock_update=true
      ;;
    CHANGELOG.md|release-notes/*|release-readiness/*|docs/*|openspec/*)
      has_evidence_update=true
      ;;
  esac
done <<< "$changed_files"

if [[ "$has_manifest_update" == true ]]; then
  if [[ "$has_lock_update" != true ]]; then
    echo "Dependency manifest changed but Cargo.lock was not updated in the same change set." >&2
    echo "Manifest/lockfile pair is required by downstream dependency-update contract." >&2
    exit 1
  fi

  if [[ "$has_evidence_update" != true ]]; then
    echo "Dependency manifest/lockfile updates require migration/verification evidence files in this change set." >&2
    echo "Update docs, openspec, or release notes to record upstream release version, migration note, and validation evidence." >&2
    exit 1
  fi
fi

echo "Issue and dependency contract checks passed for ${current_branch}."
