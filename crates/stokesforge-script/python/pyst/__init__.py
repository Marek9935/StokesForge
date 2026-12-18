"""``pyst``, the Python side of a StokesForge script (#639).

Every function here is a thin stub: it checks its arguments, sends one ``call``
to the host and returns what the reply holds. The operations themselves live in
the application (``stokesforge-script``). This is the **minimal** package of
the first lots of #639: a few operations, end to end, to prove the channel.
The rest of the surface is ported by the lots that follow.
"""

from ._client import (
    BrokenReferenceError,
    ConcurrentWriteError,
    InvalidValueError,
    UnknownPathError,
    UnknownThemeError,
    call,
)


class Handle:
    """Opaque handle to a project object: a script can neither inspect nor forge it."""

    __slots__ = ("_id", "_epoch")

    def __init__(self, id, epoch):
        object.__setattr__(self, "_id", id)
        object.__setattr__(self, "_epoch", epoch)

    def __setattr__(self, name, value):
        raise AttributeError("a Handle is frozen")

    def __repr__(self):
        return "Handle(node %d)" % self._id

    def _args(self, **more):
        args = {"id": self._id, "epoch": self._epoch}
        args.update({key: value for key, value in more.items() if value is not None})
        return args


def _handle(result):
    return Handle(result["id"], result["epoch"])


def root():
    """The handle of the current project's root folder."""
    return _handle(call("root")[0])


def resolve(path):
    """Resolves an object path (``[Book1]Sheet1!ColA``) to a handle."""
    return _handle(call("resolve", {"path": path})[0])


def column(handle):
    """A read-only numpy array holding the numeric column (a copy: not a view of the model)."""
    import numpy

    _, block = call("column", handle._args())
    return numpy.frombuffer(block, dtype="<f8")


def set_column(handle, values, *, expected_version=None):
    """Writes the whole column; the length must stay the column's."""
    import numpy

    array = numpy.asarray(values, dtype=numpy.float64)
    if array.ndim != 1:
        raise InvalidValueError("values must be one-dimensional")
    call(
        "set_column",
        handle._args(expected_version=expected_version),
        array.astype("<f8", copy=False).tobytes(),
    )


# Graphs, series groups, color bar and themes (lot L3c).
from ._graphs import (  # noqa: E402,F401
    apply_gradient, apply_theme, color_bar, group_series, plot, remove_group,
    rename_group, series, series_groups, set_graph, set_group_style,
    set_series_group, themes, ungroup,
)
