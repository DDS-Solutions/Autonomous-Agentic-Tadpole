"""
@docs ARCHITECTURE:Testing

### AI Assist Note
**Skill Forwarding Stub & Version Sync Parity Tests**:
Verifies that all `.agent/skills/*/scripts/*.py` forwarding stubs resolve cleanly to
their canonical `execution/skills/` targets, expose a callable `main()` entrypoint,
propagate CLI arguments and non-zero exit codes regardless of caller CWD, and that
every path/regex registered in `execution/sync_version.py` matches on disk.

### 🔍 Debugging & Observability
- **Failure Path**: Silent CLI no-op in a forwarding stub or stale path in `sync_version.py`.
- **Telemetry Link**: Search `[test_skill_forwarding_stubs]` in test logs.
"""

import ast
import importlib.util
import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
AGENT_SKILLS_DIR = ROOT / ".agent" / "skills"
EXEC_SKILLS_DIR = ROOT / "execution" / "skills"


def _discover_forwarding_stubs() -> list[Path]:
    stubs = []
    for path in sorted(AGENT_SKILLS_DIR.glob("*/scripts/*.py")):
        text = path.read_text(encoding="utf-8")
        if "spec_from_file_location" in text:
            stubs.append(path)
    return stubs


class TestSkillForwardingStubs(unittest.TestCase):
    """Happy, Failure, and Edge-Case verification of `.agent/skills/` stubs."""

    def test_happy_path_all_stubs_resolve_and_have_callable_main(self):
        stubs = _discover_forwarding_stubs()
        self.assertGreaterEqual(len(stubs), 16, "Expected all 16 consolidated skill stubs")

        for stub in stubs:
            rel = stub.relative_to(AGENT_SKILLS_DIR)
            canonical = EXEC_SKILLS_DIR / rel
            self.assertTrue(
                canonical.exists(),
                f"Canonical target missing for stub {stub}: {canonical}",
            )

            # Verify canonical script defines `def main(...)` via AST inspection.
            tree = ast.parse(canonical.read_text(encoding="utf-8"), filename=str(canonical))
            func_names = {
                node.name for node in tree.body if isinstance(node, ast.FunctionDef)
            }
            self.assertIn(
                "main",
                func_names,
                f"Canonical script {canonical} must define a top-level main() for stub forwarding",
            )

            # Verify stub does not silently swallow missing main() with `if hasattr(...)`.
            stub_text = stub.read_text(encoding="utf-8")
            self.assertNotIn(
                "if hasattr(_MODULE",
                stub_text,
                f"Stub {stub} must fail closed on missing main(), not silently no-op",
            )

    def test_failure_path_missing_url_exits_nonzero_for_lighthouse_and_playwright(self):
        cases = [
            (
                AGENT_SKILLS_DIR / "performance-profiling" / "scripts" / "lighthouse_audit.py",
                EXEC_SKILLS_DIR / "performance-profiling" / "scripts" / "lighthouse_audit.py",
            ),
            (
                AGENT_SKILLS_DIR / "webapp-testing" / "scripts" / "playwright_runner.py",
                EXEC_SKILLS_DIR / "webapp-testing" / "scripts" / "playwright_runner.py",
            ),
        ]

        for stub, canonical in cases:
            with self.subTest(stub=stub.name):
                stub_proc = subprocess.run(
                    [sys.executable, "-B", str(stub)],
                    capture_output=True,
                    text=True,
                    timeout=30,
                    shell=False,
                )
                canon_proc = subprocess.run(
                    [sys.executable, "-B", str(canonical)],
                    capture_output=True,
                    text=True,
                    timeout=30,
                    shell=False,
                )
                self.assertEqual(stub_proc.returncode, 1, f"{stub.name} must exit 1 when missing <url>")
                self.assertEqual(stub_proc.returncode, canon_proc.returncode)
                self.assertEqual(stub_proc.stdout.strip(), canon_proc.stdout.strip())
                # Verify usage JSON is emitted after the banner line.
                json_start = stub_proc.stdout.find("{")
                self.assertNotEqual(json_start, -1, f"Expected JSON error payload from {stub.name}")
                payload = json.loads(stub_proc.stdout[json_start:])
                self.assertIn("error", payload)

    def test_edge_case_cwd_independence_and_reimport_safety(self):
        stub = AGENT_SKILLS_DIR / "performance-profiling" / "scripts" / "lighthouse_audit.py"
        with tempfile.TemporaryDirectory() as tmpdir:
            proc = subprocess.run(
                [sys.executable, "-B", str(stub)],
                cwd=tmpdir,
                capture_output=True,
                text=True,
                timeout=30,
                shell=False,
            )
            self.assertEqual(proc.returncode, 1)
            self.assertIn("Usage:", proc.stdout)

        # Importing the same stub twice must succeed cleanly without corrupting state.
        for idx in range(2):
            spec = importlib.util.spec_from_file_location(f"test_stub_reimport_{idx}", stub)
            mod = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(mod)
            self.assertTrue(callable(getattr(mod, "main", None)))


class TestSyncVersionPaths(unittest.TestCase):
    """Regression guard ensuring every entry in execution/sync_version.py exists and matches."""

    def test_all_sync_version_paths_exist_and_match_regex(self):
        sync_script = ROOT / "execution" / "sync_version.py"
        spec = importlib.util.spec_from_file_location("tadpole_sync_version_test", sync_script)
        mod = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(mod)

        missing_files = []
        pattern_misses = []
        for rel_path, pattern in mod.PATHS.items():
            full_path = ROOT / rel_path
            if not full_path.exists():
                missing_files.append(rel_path)
                continue
            content = full_path.read_text(encoding="utf-8")
            if not re.search(pattern, content, re.MULTILINE):
                pattern_misses.append((rel_path, pattern))

        self.assertEqual(missing_files, [], f"sync_version.PATHS references missing files: {missing_files}")
        self.assertEqual(pattern_misses, [], f"sync_version.PATHS regex missed files: {pattern_misses}")


if __name__ == "__main__":
    unittest.main()

# Metadata: [test_skill_forwarding_stubs]
