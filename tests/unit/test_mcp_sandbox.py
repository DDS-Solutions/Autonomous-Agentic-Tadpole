"""
@docs ARCHITECTURE:Core

### AI Assist Note
**test_mcp_sandbox**: Core technical resource for the Tadpole OS infrastructure.

### 🔍 Debugging & Observability
- **Failure Path**: Script crash or unexpected exception.
- **Telemetry Link**: Search `[test_mcp_sandbox]` in system logs.
"""

import unittest
import sys
from pathlib import Path

# Add execution directory to sys.path
sys.path.append(str(Path(__file__).parent.parent.parent / "execution"))

import tadpole_mcp_server

class TestMcpSandbox(unittest.TestCase):
    def test_validate_arguments_success(self):
        schema = {
            "type": "object",
            "required": ["symbol_name", "retries"],
            "properties": {
                "symbol_name": {"type": "string"},
                "retries": {"type": "integer"},
                "timeout": {"type": "number"},
                "verbose": {"type": "boolean"},
                "items": {"type": "array"},
                "config": {"type": "object"}
            }
        }
        
        args = {
            "symbol_name": "TestClass",
            "retries": 3,
            "timeout": 15.5,
            "verbose": True,
            "items": [1, 2, 3],
            "config": {"key": "val"}
        }
        
        # Should not raise any exceptions
        try:
            tadpole_mcp_server.validate_arguments(args, schema)
        except Exception as e:
            self.fail(f"validate_arguments raised unexpected exception: {e}")

    def test_validate_arguments_missing_required(self):
        schema = {
            "type": "object",
            "required": ["symbol_name"],
            "properties": {
                "symbol_name": {"type": "string"}
            }
        }
        args = {}
        with self.assertRaises(ValueError) as ctx:
            tadpole_mcp_server.validate_arguments(args, schema)
        self.assertIn("Missing required parameter", str(ctx.exception))

    def test_validate_arguments_type_mismatch(self):
        schema = {
            "type": "object",
            "properties": {
                "retries": {"type": "integer"},
                "verbose": {"type": "boolean"}
            }
        }
        
        # retries is string instead of integer
        with self.assertRaises(TypeError) as ctx:
            tadpole_mcp_server.validate_arguments({"retries": "3"}, schema)
        self.assertIn("must be an integer", str(ctx.exception))
        
        # verbose is int instead of boolean
        with self.assertRaises(TypeError) as ctx:
            tadpole_mcp_server.validate_arguments({"verbose": 1}, schema)
        self.assertIn("must be a boolean", str(ctx.exception))

    def test_validate_arguments_empty_or_none_schema(self):
        # Empty and non-dict schemas should be handled gracefully without error
        tadpole_mcp_server.validate_arguments({"any": "key"}, None)
        tadpole_mcp_server.validate_arguments({"any": "key"}, {})
        tadpole_mcp_server.validate_arguments({}, {})

    def test_mcp_import_resilience(self):
        # Ensure HAS_MCP flag exists and module is safely loaded
        self.assertTrue(hasattr(tadpole_mcp_server, "HAS_MCP"))
        self.assertIsInstance(tadpole_mcp_server.HAS_MCP, bool)
        self.assertTrue(callable(tadpole_mcp_server.validate_arguments))

    def test_decorators_resilient_without_list_tools(self):
        list_dec = tadpole_mcp_server._list_tools_decorator()
        call_dec = tadpole_mcp_server._call_tool_decorator()
        self.assertTrue(callable(list_dec))
        self.assertTrue(callable(call_dec))
        
        @list_dec
        def dummy_list():
            return []
            
        @call_dec
        def dummy_call():
            return []
            
        self.assertEqual(dummy_list(), [])
        self.assertEqual(dummy_call(), [])

    def test_sandbox_blocks_shell_operators(self):
        import asyncio
        tadpole_mcp_server._TOOL_MANIFESTS["bad_shell"] = {
            "name": "bad_shell",
            "execution_command": "python script.py | rm -rf /"
        }
        res = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_shell", {}))
        self.assertIn("Shell Scanner compliance", str(res[0]))

    def test_sandbox_blocks_disallowed_flags(self):
        import asyncio
        tadpole_mcp_server._TOOL_MANIFESTS["bad_flag"] = {
            "name": "bad_flag",
            "execution_command": "python -m http.server"
        }
        res = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_flag", {}))
        self.assertIn("Inline command evaluation and module execution flags", str(res[0]))

    def test_sandbox_blocks_unauthorized_executable(self):
        import asyncio
        tadpole_mcp_server._TOOL_MANIFESTS["bad_exe"] = {
            "name": "bad_exe",
            "execution_command": "bash /bin/evil.sh"
        }
        res = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_exe", {}))
        self.assertIn("not in the system allowlist", str(res[0]))

    def test_sandbox_blocks_outside_workspace(self):
        import asyncio
        tadpole_mcp_server._TOOL_MANIFESTS["bad_path"] = {
            "name": "bad_path",
            "execution_command": "python ../../outside.py"
        }
        res = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_path", {}))
        self.assertIn("resides outside workspace boundary", str(res[0]))

    def test_sandbox_default_deny_host_execution(self):
        import asyncio
        import os
        tadpole_mcp_server._TOOL_MANIFESTS["valid_skill"] = {
            "name": "valid_skill",
            "execution_command": "python execution/parity_guard.py"
        }
        # By default (ALLOW_HOST_SKILL_EXECUTION unset or false), host execution is blocked
        old_val = os.environ.get("ALLOW_HOST_SKILL_EXECUTION")
        try:
            if "ALLOW_HOST_SKILL_EXECUTION" in os.environ:
                del os.environ["ALLOW_HOST_SKILL_EXECUTION"]
            res = asyncio.run(tadpole_mcp_server.handle_call_tool("valid_skill", {}))
            self.assertIn("Unsandboxed host execution is disabled by default", str(res[0]))
        finally:
            if old_val is not None:
                os.environ["ALLOW_HOST_SKILL_EXECUTION"] = old_val

    def test_sandbox_blocks_combined_short_flags_and_flag_prefixed_outside_script(self):
        import asyncio
        tadpole_mcp_server._TOOL_MANIFESTS["bad_combined_flag"] = {
            "name": "bad_combined_flag",
            "execution_command": 'python -c"import os"'
        }
        res1 = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_combined_flag", {}))
        self.assertIn("Inline command evaluation and module execution flags", str(res1[0]))

        tadpole_mcp_server._TOOL_MANIFESTS["bad_flag_then_outside"] = {
            "name": "bad_flag_then_outside",
            "execution_command": "python -u ../../outside.py"
        }
        res2 = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_flag_then_outside", {}))
        self.assertIn("resides outside workspace boundary", str(res2[0]))

        tadpole_mcp_server._TOOL_MANIFESTS["bad_bundled_flag"] = {
            "name": "bad_bundled_flag",
            "execution_command": "python -uc execution/parity_guard.py"
        }
        res3 = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_bundled_flag", {}))
        self.assertIn("Inline command evaluation and module execution flags", str(res3[0]))

        # Argument-taking flags like -W / -X must not shift positional script validation.
        tadpole_mcp_server._TOOL_MANIFESTS["bad_arg_taking_flag"] = {
            "name": "bad_arg_taking_flag",
            "execution_command": "python -W ignore ../../outside.py"
        }
        res4 = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_arg_taking_flag", {}))
        self.assertIn("Unsupported Python interpreter flag", str(res4[0]))

        # `--` terminates interpreter flags and still enforces script boundary on next token.
        tadpole_mcp_server._TOOL_MANIFESTS["bad_double_dash_outside"] = {
            "name": "bad_double_dash_outside",
            "execution_command": "python -- ../../outside.py"
        }
        res5 = asyncio.run(tadpole_mcp_server.handle_call_tool("bad_double_dash_outside", {}))
        self.assertIn("resides outside workspace boundary", str(res5[0]))

    def test_modular_base_skill_honors_default_deny_and_workspace_containment(self):
        import asyncio
        import os
        import tempfile

        tadpole_mcp_server.load_skills()
        tool_names = [
            (t.name if hasattr(t, "name") else t.get("name"))
            for t in tadpole_mcp_server._TOOLS_CACHE
        ]
        # No duplicate tool registrations and no example toy skills exposed by default.
        self.assertEqual(len(tool_names), len(set(tool_names)), f"Duplicate MCP tools found: {tool_names}")
        self.assertNotIn("greeting_skill", tool_names)
        self.assertNotIn("research_orchestrator", tool_names)
        self.assertIn("security_scan", tadpole_mcp_server._SKILL_REGISTRY.skills)
        self.assertIn("verify_ai_context", tadpole_mcp_server._SKILL_REGISTRY.skills)

        old_allow = os.environ.get("ALLOW_HOST_SKILL_EXECUTION")
        old_root = os.environ.get("WORKSPACE_ROOT")
        try:
            os.environ.pop("ALLOW_HOST_SKILL_EXECUTION", None)
            blocked = asyncio.run(tadpole_mcp_server.handle_call_tool("security_scan", {"project_path": "."}))
            self.assertIn("Unsandboxed host execution is disabled by default", str(blocked[0]))

            # Even when host execution is explicitly allowed, outside paths must be blocked.
            with tempfile.TemporaryDirectory() as tmpdir:
                os.environ["ALLOW_HOST_SKILL_EXECUTION"] = "true"
                os.environ["WORKSPACE_ROOT"] = tmpdir
                sec_res = asyncio.run(
                    tadpole_mcp_server.handle_call_tool("security_scan", {"project_path": "../../outside"})
                )
                ctx_res = asyncio.run(
                    tadpole_mcp_server.handle_call_tool("verify_ai_context", {"path": "../../outside"})
                )
                self.assertIn("outside workspace boundary", str(sec_res[0]))
                self.assertIn("outside workspace boundary", str(ctx_res[0]))
        finally:
            if old_allow is None:
                os.environ.pop("ALLOW_HOST_SKILL_EXECUTION", None)
            else:
                os.environ["ALLOW_HOST_SKILL_EXECUTION"] = old_allow
            if old_root is None:
                os.environ.pop("WORKSPACE_ROOT", None)
            else:
                os.environ["WORKSPACE_ROOT"] = old_root

if __name__ == "__main__":
    unittest.main()

# Metadata: [test_mcp_sandbox]
