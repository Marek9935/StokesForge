"""Values between a script and the host (#639, lot L3a), standard library only.

What travels, and how:

- a **handle** is ``{"id": n, "epoch": n}`` in the header; the class
  :class:`Handle` is opaque and cannot be built by a script;
- a **float** is a JSON number, except NaN and the infinities, which are the
  strings ``"nan"``, ``"inf"``, ``"-inf"`` (:func:`enc_float`, :func:`dec_float`);
  in a list of **cells** a string is a text, so there they are
  ``{"f": "nan" | "inf" | "-inf"}`` (:func:`enc_cell_float`). The header never
  holds a non-finite number (protocol 1), and ``null`` is never a NaN: ``None``,
  ``""``, NaN and ``-0.0`` stay four different cells;
- a **list of cells** or of handles, and any text that may be long, goes as JSON
  bytes in the **block** (:func:`json_block`, :func:`read_json`): the header is
  capped at 1 MiB, the block is not;
- a numeric array goes as little-endian float64 in the block, bit for bit.

The messages of the errors raised here are the ones the embedded engine raised.
"""

import array
import json
import math
import os
import sys

#: The cap of a column (``stokesforge_core::column::MAX_COLUMN_ROWS``; a Rust
#: test keeps the two equal).
MAX_COLUMN_ROWS = 100000000

#: The only way to build a Handle: the module keeps it, a script has none.
_TOKEN = object()


class Handle:
    """Opaque handle to a project object: a script can neither inspect nor forge it."""

    __slots__ = ("_id", "_epoch")

    def __init__(self, token, id, epoch):
        if token is not _TOKEN:
            raise TypeError("cannot create 'pyst.Handle' instances")
        object.__setattr__(self, "_id", id)
        object.__setattr__(self, "_epoch", epoch)

    def __setattr__(self, name, value):
        raise AttributeError("a Handle is frozen")

    def __repr__(self):
        return "Handle(node %d)" % self._id


Handle.__module__ = "pyst"


def make_handle(result):
    """The handle of a ``{"id", "epoch"}`` the host sent."""
    return Handle(_TOKEN, result["id"], result["epoch"])


def handle_json(handle, name="handle"):
    """``{"id", "epoch"}`` of a handle; ``TypeError`` for anything else."""
    if not isinstance(handle, Handle):
        raise TypeError(
            "argument '%s': '%s' object cannot be converted to 'Handle'"
            % (name, type(handle).__name__)
        )
    return {"id": handle._id, "epoch": handle._epoch}


# -- argument checks (the TypeError PyO3 raised for a wrong argument type) -----------


def _refuse(name, value, expected):
    raise TypeError(
        "argument '%s': '%s' object cannot be converted to '%s'"
        % (name, type(value).__name__, expected)
    )


def check_str(value, name):
    if not isinstance(value, str):
        _refuse(name, value, "PyString")
    return value


def check_opt_str(value, name):
    return None if value is None else check_str(value, name)


def check_usize(value, name):
    """A non-negative integer."""
    if not isinstance(value, int):
        if hasattr(value, "__index__"):
            value = value.__index__()
        else:
            _refuse(name, value, "PyInt")
    if value < 0:
        raise OverflowError("can't convert negative int to unsigned")
    if value > 0xFFFFFFFFFFFFFFFF:
        raise OverflowError("Python int too large to convert to C usize")
    return int(value)


def check_opt_usize(value, name):
    return None if value is None else check_usize(value, name)


def check_f64(value, name):
    """A float, or anything with ``__float__`` / ``__index__``, as a Python float."""
    if isinstance(value, float):
        return value
    if isinstance(value, (str, bytes)):
        _refuse(name, value, "PyFloat")
    try:
        return float(value)
    except (TypeError, ValueError):
        _refuse(name, value, "PyFloat")


def check_panel(panel, name="panel"):
    if not isinstance(panel, tuple) or len(panel) != 2:
        if isinstance(panel, tuple):
            raise TypeError("argument '%s': expected a tuple of size 2, got a tuple of size %d" % (name, len(panel)))
        _refuse(name, panel, "PyTuple")
    return [check_usize(panel[0], name), check_usize(panel[1], name)]


def path_text(path, name="path"):
    """The path as text, absolute against the **script's** working directory."""
    try:
        text = os.fspath(path)
    except TypeError:
        _refuse(name, path, "PathBuf")
    if isinstance(text, bytes):
        _refuse(name, path, "PathBuf")
    if not os.path.isabs(text):
        text = os.path.join(os.getcwd(), text)
    return text


# -- floats ----------------------------------------------------------------------------


def enc_float(value):
    """A float as the header can say it: a number, or ``"nan"`` / ``"inf"`` /
    ``"-inf"`` (the convention of every lot). ``-0.0`` is the number ``-0.0``."""
    if value != value:
        return "nan"
    if value == math.inf:
        return "inf"
    if value == -math.inf:
        return "-inf"
    return value


def dec_float(value):
    """The float a header holds (see :func:`enc_float`)."""
    return float(value)  # float("nan"), float("inf"), float("-inf") read themselves


def enc_cell_float(value):
    """A float **cell**: a string is a text cell there, so the non-finite ones
    are ``{"f": "nan" | "inf" | "-inf"}``."""
    encoded = enc_float(value)
    return {"f": encoded} if isinstance(encoded, str) else encoded


def dec_cell_float(value):
    if isinstance(value, dict):
        return float(value["f"])
    return float(value)


# -- the block -----------------------------------------------------------------------------


def pad(data):
    """Bytes padded with zeros to a whole number of float64 (the block unit)."""
    return data + b"\0" * (-len(data) % 8)


def json_block(value):
    """``(length in bytes, block)`` for a JSON value that travels in the block."""
    data = json.dumps(value, separators=(",", ":"), allow_nan=False).encode("utf-8")
    return len(data), pad(data)


def read_json(result, block):
    """The JSON value of an answer whose block holds ``result["json_len"]`` bytes."""
    return json.loads(bytes(block[: result["json_len"]]).decode("utf-8"))


def floats(block):
    """The float64 values of a block, as a list (bit for bit)."""
    values = array.array("d")
    values.frombytes(block)
    if sys.byteorder == "big":
        values.byteswap()
    return values.tolist()
