"""Real Cargo and Git controls for the pre-Cargo mtime entry point; no external Python packages."""
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest

sys.dont_write_bytecode = True

spec = importlib.util.spec_from_file_location("mtimes", Path(__file__).with_name("restore-mtimes.py"))
mtimes = importlib.util.module_from_spec(spec)
spec.loader.exec_module(mtimes)


class SourceTimes(unittest.TestCase):
    def test_same_commit_is_fresh_and_child_rebuilds_changed_crate_and_dependents(self):
        with tempfile.TemporaryDirectory(prefix="atlas-ci-mtimes-") as temporary:
            root = Path(temporary)
            git = lambda *args: mtimes.git(root, *args)
            git("init", "-q")
            (root / "Cargo.toml").write_text('[workspace]\nresolver = "3"\nmembers = ["a", "b", "c"]\n')
            for name in ["a", "b", "c"]:
                (root / name).mkdir()
                (root / name / "Cargo.toml").write_text(
                    f'[package]\nname = "mtime-{name}"\nversion = "0.0.0"\nedition = "2024"\n'
                    '[lib]\npath = "lib.rs"\n' +
                    ('[dependencies]\nmtime-a = { path = "../a" }\n' if name == "c" else ''))
                (root / name / "lib.rs").write_text(
                    'pub fn value() -> u32 { mtime_a::value() }\n' if name == "c" else
                    'pub fn value() -> u32 { 1 }\n')
            # Use explicit synthetic old commit times, even for the child: both predate CI builds.
            def commit(date, subject):
                git("add", "Cargo.toml", "a", "b", "c")
                commit_env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
                commit_env.update(GIT_AUTHOR_DATE=date, GIT_COMMITTER_DATE=date)
                subprocess.check_call(["git", "-C", str(root), "-c", "user.name=CI fixture",
                    "-c", "user.email=ci@example.invalid", "-c", "commit.gpgsign=false",
                    "-c", "core.hooksPath=/dev/null", "commit", "-qm", subject], env=commit_env)
            commit("2001-01-01T00:00:00Z", "fixture parent")
            env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
            env["CARGO_TARGET_DIR"] = str(root / "target")
            env["CARGO_INCREMENTAL"] = "0"
            env["RUSTC_WRAPPER"] = ""
            env["RUSTC_WORKSPACE_WRAPPER"] = ""
            def build():
                output = subprocess.check_output(
                    ["cargo", "build", "--offline", "--message-format=json"], cwd=root, env=env)
                return {item["target"]["name"]: item["fresh"] for line in output.splitlines()
                        if (item := json.loads(line))["reason"] == "compiler-artifact"}
            mtimes.restore(root)
            self.assertTrue(all(not fresh for fresh in build().values()))
            source = root / "a/lib.rs"
            expected = int(git("log", "-1", "--format=%ct", "--", "a/lib.rs"))
            self.assertEqual(source.stat().st_mtime_ns, expected * 1_000_000_000)
            # Simulate fresh checkout times: control is dirty without restoration.
            os.utime(source, None)
            self.assertFalse(build()["mtime_a"])
            mtimes.restore(root)
            self.assertTrue(all(build().values()))
            mtimes.restore(root)
            self.assertTrue(all(build().values()))
            source.write_text('pub fn value() -> u32 { 2 }\n')
            with self.assertRaisesRegex(RuntimeError, "clean tracked"):
                mtimes.restore(root)
            commit("2001-01-02T00:00:00Z", "fixture child touches a")
            mtimes.restore(root)
            rebuilt = build()
            self.assertFalse(rebuilt["mtime_a"])
            self.assertFalse(rebuilt["mtime_c"])
            self.assertTrue(rebuilt["mtime_b"])
            mtimes.restore(root)
            self.assertTrue(all(build().values()))
            # Control: loss of source provenance invalidates rather than trusting stale products.
            (root / "target/debug/ci-source-state.json").unlink()
            mtimes.restore(root)
            self.assertTrue(all(not fresh for fresh in build().values()))
            clone = root / "shallow"
            git("clone", "-q", "--depth", "1", root.as_uri(), str(clone))
            with self.assertRaisesRegex(RuntimeError, "full history"):
                mtimes.restore(clone)


if __name__ == "__main__":
    unittest.main()
