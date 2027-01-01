"""
@docs ARCHITECTURE:Registry:Skills
### AI Assist Note
Compatibility entry point forwarding to the canonical `execution/skills/testing-patterns/scripts/test_runner.py` script.
### 🔍 Debugging & Observability
- **Failure Path**: Missing canonical script or unreadable project files.
- **Telemetry Link**: Search `[test_runner]` in logs.
"""
import importlib.util
from pathlib import Path

_SOURCE = Path(__file__).resolve().parents[4] / "execution/skills/testing-patterns/scripts/test_runner.py"
_SPEC = importlib.util.spec_from_file_location("tadpole_skill_test_runner", _SOURCE)
_MODULE = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(_MODULE)
globals().update({k: v for k, v in vars(_MODULE).items() if not k.startswith("__")})

if __name__ == "__main__":
    if hasattr(_MODULE, "main"):
        _MODULE.main()

# Metadata: [test_runner]
