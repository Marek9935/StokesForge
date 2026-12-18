"""Frames and hello of protocol 1 (#638), standard library only.

This module is the Python half of ``frame.rs``, ``message.rs`` and
``handshake.rs`` of ``stokesforge-extensions``: nothing here knows what an
extension, a tool or a column is, so that any other client of the same
protocol (the console of #639) can reuse it as it is. It must not import
anything but the standard library (the child imports it before numpy).

A frame is ``<II`` (header length in bytes, block length in float64 values),
a UTF-8 JSON header with no non-finite number, then the block: little-endian
float64, never text.
"""

import json
import struct
import sys

#: Version of the framed protocol (``handshake::PROTOCOL``).
PROTOCOL = 1
#: Largest header, in bytes (``frame::MAX_HEADER_BYTES``).
MAX_HEADER_BYTES = 1 << 20
#: Largest block, in float64 values (``frame::MAX_BLOCK_F64``).
MAX_BLOCK_F64 = 1 << 25
_PREFIX = struct.Struct("<II")


class Eof(Exception):
    """The other end closed the channel (cleanly or in the middle of a frame)."""


class ProtocolError(Exception):
    """The other end is alive and wrong (over the cap, bad JSON, bad block)."""


def _refuse_constant(name):
    raise ProtocolError("the header holds a number that is not finite: %s" % name)


def read_exact(stream, count):
    """Reads exactly ``count`` bytes; raises :class:`Eof` if the stream ends."""
    chunks = []
    missing = count
    while missing:
        chunk = stream.read(missing)
        if not chunk:
            raise Eof()
        chunks.append(chunk)
        missing -= len(chunk)
    return b"".join(chunks)


def read_frame(stream):
    """Reads one frame: ``(header dict, block bytes)``.

    The block is an immutable ``bytes`` of ``8 * n`` bytes, so that a numpy
    view of it is read-only.
    """
    try:
        header_len, block_len = _PREFIX.unpack(read_exact(stream, _PREFIX.size))
    except OSError as err:
        raise Eof() from err
    if header_len > MAX_HEADER_BYTES:
        raise ProtocolError("header of %d exceeds the cap of %d" % (header_len, MAX_HEADER_BYTES))
    if block_len > MAX_BLOCK_F64:
        raise ProtocolError("block of %d exceeds the cap of %d" % (block_len, MAX_BLOCK_F64))
    try:
        raw = read_exact(stream, header_len)
        block = read_exact(stream, block_len * 8) if block_len else b""
    except OSError as err:
        raise Eof() from err
    try:
        header = json.loads(raw.decode("utf-8"), parse_constant=_refuse_constant)
    except (UnicodeDecodeError, ValueError) as err:
        if isinstance(err, ProtocolError):
            raise
        raise ProtocolError("malformed frame: %s" % (err,)) from err
    if not isinstance(header, dict) or not isinstance(header.get("type"), str):
        raise ProtocolError("malformed frame: the header has no type")
    return header, block


def encode_frame(header, block=b""):
    """Encodes one frame; ``block`` is little-endian float64 bytes."""
    raw = json.dumps(header, allow_nan=False, separators=(",", ":")).encode("utf-8")
    if len(raw) > MAX_HEADER_BYTES:
        raise ValueError("header of %d exceeds the cap of %d" % (len(raw), MAX_HEADER_BYTES))
    if len(block) % 8:
        raise ValueError("the block is not a whole number of float64")
    if len(block) // 8 > MAX_BLOCK_F64:
        raise ValueError(
            "block of %d values exceeds the cap of %d" % (len(block) // 8, MAX_BLOCK_F64)
        )
    return _PREFIX.pack(len(raw), len(block) // 8) + raw + bytes(block)


def write_all(stream, data):
    """Writes every byte of ``data`` and flushes."""
    view = memoryview(data)
    while view:
        written = stream.write(view)
        if written is None:
            written = len(view)
        view = view[written:]
    stream.flush()


def write_frame(stream, header, block=b""):
    """Writes one frame in a single call of :func:`write_all`."""
    write_all(stream, encode_frame(header, block))


def child_hello(tools, ui=None):
    """The first message of a child."""
    hello = {"type": "hello", "protocol": PROTOCOL, "tools": list(tools)}
    if ui is not None:
        hello["ui"] = ui
    return hello


def host_hello():
    """The first message of a host."""
    return {"type": "hello", "protocol": PROTOCOL}


def error_message(kind, message, request_id=None):
    """An ``error`` message; without ``request_id`` it is about the process."""
    header = {"type": "error", "kind": kind, "message": message}
    if request_id is not None:
        header["request_id"] = request_id
    return header


def check_little_endian():
    """The block is little-endian float64 written as the machine holds it."""
    if sys.byteorder != "little":
        raise ProtocolError("this machine is not little-endian")
