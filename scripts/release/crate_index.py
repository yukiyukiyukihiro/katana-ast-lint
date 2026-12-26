"""公開済みのクレートについて、取得・解析に成功した索引だけで公開可否を決める。"""
import json
import re
import subprocess
import sys


def index_url(package):
    if not re.fullmatch(r"[a-zA-Z0-9_-]+", package):
        raise ValueError(f"Invalid crate name: {package}")
    name = package.lower()
    if len(name) < 3:
        prefix = str(len(name))
    elif len(name) == 3:
        prefix = f"3/{name[0]}"
    else:
        prefix = f"{name[:2]}/{name[2:4]}"
    return f"https://index.crates.io/{prefix}/{name}"


def published_versions(package, content):
    versions = set()
    for line in content.splitlines():
        entry = json.loads(line)
        version = entry["vers"]
        if entry["name"] != package or not isinstance(version, str) or not version:
            raise ValueError(f"Invalid index entry for {package}")
        versions.add(version)
    if not versions:
        raise ValueError(f"Empty index for {package}")
    return versions


def check(package, version):
    content = subprocess.check_output(["curl", "-fsS", index_url(package)])
    if version in published_versions(package, content):
        raise SystemExit(f"{package} {version} is already published on crates.io.")
    print(f"{package} {version} is not published on crates.io.")


if __name__ == "__main__":
    check(*sys.argv[1:])
