"""公開先の読取エラーと未公開を区別する。"""
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from crate_index import index_url, published_versions


SCRIPTS = Path(__file__).resolve().parent


class IndexTests(unittest.TestCase):
    def test_package_path(self):
        self.assertEqual(index_url("katana-ast-lint"), "https://index.crates.io/ka/ta/katana-ast-lint")

    def test_includes_yanked_versions(self):
        index = b'{"name":"kal","vers":"1.0.0","yanked":true}\n{"name":"kal","vers":"1.0.1"}\n'
        self.assertEqual(published_versions("kal", index), {"1.0.0", "1.0.1"})

    def test_invalid_inputs_block_publication(self):
        for content in [b"", b"{}", b'{"name":"bad","vers":"0"}', b'{"name":"kal","vers":"1"}\n{']:
            with self.subTest(content=content), self.assertRaises((ValueError, KeyError)):
                published_versions("kal", content)


class TagTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        self.git("init", "-b", "release/v1.0.0")
        self.git("config", "user.name", "Release Test")
        self.git("config", "user.email", "release@example.test")
        self.git("commit", "--allow-empty", "-m", "initial #1")
        self.git("init", "--bare", "origin.git")
        self.git("remote", "add", "origin", str(self.root / "origin.git"))

    def git(self, *args):
        return subprocess.run(["git", "-c", "commit.gpgSign=false", "-c", "tag.gpgSign=false", *args],
                              cwd=self.root, check=True, capture_output=True)

    def ensure(self, remote="origin"):
        env = {k: v for k, v in os.environ.items() if not k.startswith("RELEASE_GPG_")}
        return subprocess.run([SCRIPTS / "ensure-signed-release-tag.sh", "v1.0.0", remote],
                              cwd=self.root, text=True, capture_output=True, env=env)

    def test_failed_lookup_stops_before_tag_creation(self):
        result = self.ensure(str(self.root / "missing.git"))
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("missing.git", result.stderr)
        self.assertNotIn("RELEASE_GPG_KEY", result.stderr)

    def test_only_reuse_annotated_tag_on_current_commit(self):
        self.git("tag", "-a", "v1.0.0", "-m", "release")
        self.git("push", "origin", "refs/tags/v1.0.0")
        result = self.ensure()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.git("commit", "--allow-empty", "-m", "next #1")
        self.assertNotEqual(self.ensure().returncode, 0)

    def test_lightweight_tag_is_rejected(self):
        self.git("tag", "v1.0.0")
        self.git("push", "origin", "refs/tags/v1.0.0")
        self.assertNotEqual(self.ensure().returncode, 0)


if __name__ == "__main__":
    unittest.main()
