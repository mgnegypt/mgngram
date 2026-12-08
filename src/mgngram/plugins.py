"""Plugin loading: bot features as separate modules.

A plugin module exposes ``register(app, context)`` (or a ``PLUGIN``
object with that method). ``load_plugins`` imports modules by name or
from a directory, registers each in isolation, and reports failures
instead of letting one broken plugin kill the whole bot.
"""

from __future__ import annotations

import importlib
import importlib.util
import logging
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

log = logging.getLogger(__name__)


@dataclass
class PluginResult:
    name: str
    ok: bool
    error: str = ""


@dataclass
class PluginReport:
    results: list[PluginResult] = field(default_factory=list)

    @property
    def loaded(self) -> list[str]:
        return [result.name for result in self.results if result.ok]

    @property
    def failed(self) -> list[PluginResult]:
        return [result for result in self.results if not result.ok]


def _register_module(app: Any, module: Any, context: Any) -> None:
    plugin = getattr(module, "PLUGIN", None)
    register = getattr(plugin, "register", None) or getattr(module, "register", None)
    if register is None:
        raise AttributeError(
            f"Plugin {module.__name__!r} has no register(app, context) function."
        )
    register(app, context)


def load_plugins(
    app: Any,
    modules: list[str] | None = None,
    *,
    directory: str | Path | None = None,
    context: Any = None,
    disabled: set[str] | None = None,
) -> PluginReport:
    """Load plugins by module name and/or from a directory of .py files."""
    disabled = disabled or set()
    report = PluginReport()

    for name in modules or []:
        if name in disabled:
            continue
        try:
            module = importlib.import_module(name)
            _register_module(app, module, context)
            report.results.append(PluginResult(name, True))
        except Exception as error:
            log.exception("plugin %s failed to load", name)
            report.results.append(
                PluginResult(name, False, f"{type(error).__name__}: {error}")
            )

    if directory is not None:
        for path in sorted(Path(directory).glob("*.py")):
            name = path.stem
            if name.startswith("_") or name in disabled:
                continue
            try:
                spec = importlib.util.spec_from_file_location(
                    f"mgngram_plugin_{name}", path
                )
                if spec is None or spec.loader is None:
                    raise ImportError(f"Cannot load plugin file {path}")
                module = importlib.util.module_from_spec(spec)
                spec.loader.exec_module(module)
                _register_module(app, module, context)
                report.results.append(PluginResult(name, True))
            except Exception as error:
                log.exception("plugin %s failed to load", name)
                report.results.append(
                    PluginResult(name, False, f"{type(error).__name__}: {error}")
                )
    return report
