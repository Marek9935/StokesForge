"""The file environment of one script-file run (#552, moved to the runner by #639).

A file run behaves like ``python file.py``: its folder comes first in
``sys.path``, ``__file__`` and ``sys.argv`` describe it, ``sys.modules["__main__"]``
is its namespace, and nothing is written next to it (``__pycache__``). What it
changes in the process (``sys.path``, ``sys.argv``, ``sys.modules``,
``sys.dont_write_bytecode``) is put back by :func:`leave`, and the modules
imported from the script's folder are forgotten so that an edited helper is
read again at the next run.

:func:`enter` runs **before** the runner arms the interruption and
:func:`leave` **after** it disarmed it, so that a Stop can never fire inside the
import machinery.
"""
import sys, os, types, importlib, importlib.machinery

def _norm(p):
    return os.path.normcase(os.path.abspath(os.fspath(p)))

def _under(p, root):
    try:
        return os.path.commonpath([p, root]) == root
    except ValueError:
        return False

def _origins(mod):
    out = []
    f = getattr(mod, "__file__", None)
    if isinstance(f, str):
        out.append(_norm(f))
    try:
        for entry in list(getattr(mod, "__path__", None) or ()):
            if isinstance(entry, str):
                out.append(_norm(entry))
    except Exception:
        pass
    return out

def purge(folder):
    """Forget the modules that live under `folder` (and not under the interpreter prefix)."""
    root = _norm(folder)
    prefixes = {_norm(p) for p in (sys.prefix, sys.exec_prefix, sys.base_prefix, sys.base_exec_prefix)}
    suffixes = tuple(importlib.machinery.EXTENSION_SUFFIXES)
    doomed = []
    keep = set()
    for name, mod in list(sys.modules.items()):
        if name == "__main__" or mod is None or name == "pyst" or name.startswith("pyst."):
            continue
        origins = _origins(mod)
        if not origins or any(_under(o, p) for o in origins for p in prefixes):
            continue
        if not any(_under(o, root) for o in origins):
            continue
        f = getattr(mod, "__file__", None)
        if isinstance(f, str) and f.endswith(suffixes):
            # A native extension cannot be initialised twice: keep it and
            # the packages that hold it.
            parts = name.split(".")
            for i in range(1, len(parts) + 1):
                keep.add(".".join(parts[:i]))
            continue
        doomed.append(name)
    for name in doomed:
        if name not in keep:
            sys.modules.pop(name, None)
    importlib.invalidate_caches()

_MISSING = object()

def enter(folder, path, builtins_module, pyst_module):
    folder = os.fspath(folder)
    path = os.fspath(path)
    state = (
        sys.path,
        list(sys.path),
        getattr(sys, "argv", _MISSING),
        sys.modules.get("__main__", _MISSING),
        sys.dont_write_bytecode,
    )
    purge(folder)
    sys.path.insert(0, folder)
    sys.argv = [path]
    sys.dont_write_bytecode = True
    ns = types.ModuleType("__main__")
    ns.__builtins__ = builtins_module
    ns.pyst = pyst_module
    ns.__file__ = os.path.abspath(path)
    sys.modules["__main__"] = ns
    importlib.invalidate_caches()
    return state, ns

def leave(state, folder):
    path_obj, saved_path, argv, main, dont_write = state
    path_obj[:] = saved_path
    sys.path = path_obj
    if argv is _MISSING:
        if hasattr(sys, "argv"):
            del sys.argv
    else:
        sys.argv = argv
    if main is _MISSING:
        sys.modules.pop("__main__", None)
    else:
        sys.modules["__main__"] = main
    sys.dont_write_bytecode = dont_write
    purge(folder)
