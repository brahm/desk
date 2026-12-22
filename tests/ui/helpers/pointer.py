# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later

"""A pointer for a compositor of wlroots without a screen, as Sway in
tests/ui/wayland.py: it speaks the protocol of Wayland itself, because
the tool of the distributions brings a new pointer at each command, and a
menu closes when the pointer that opened it goes away.

The protocol is wlr-virtual-pointer-unstable-v1.
"""

import socket
import struct
import time

BUTTON_LEFT = 0x110
DISPLAY, REGISTRY, CALLBACK, SEAT, MANAGER, POINTER = range(1, 7)


def _string(text):
    data = text.encode() + b"\0"
    return struct.pack("=I", len(data)) + data + b"\0" * (-len(data) % 4)


class Pointer:
    """The pointer of the compositor whose socket is `path`, on an output
    of `width` by `height` pixels."""

    def __init__(self, path, width, height):
        self.size = (width, height)
        self.socket = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        self.socket.settimeout(10)
        self.socket.connect(str(path))
        self._send(DISPLAY, 1, struct.pack("=I", REGISTRY))
        globals_ = self._globals()
        for interface, new in (("wl_seat", SEAT), ("zwlr_virtual_pointer_manager_v1", MANAGER)):
            name = struct.pack("=I", globals_[interface])
            self._send(REGISTRY, 0, name + _string(interface) + struct.pack("=II", 1, new))
        self._send(MANAGER, 0, struct.pack("=II", SEAT, POINTER))

    def _send(self, target, opcode, body=b""):
        self.socket.sendall(struct.pack("=IHH", target, opcode, 8 + len(body)) + body)

    def _read(self, size):
        data = b""
        while len(data) < size:
            part = self.socket.recv(size - len(data))
            if not part:
                raise ConnectionError("the compositor closed the connection")
            data += part
        return data

    def _globals(self):
        """The name of each interface of the compositor."""
        self._send(DISPLAY, 0, struct.pack("=I", CALLBACK))
        found = {}
        while True:
            sender, opcode, size = struct.unpack("=IHH", self._read(8))
            body = self._read(size - 8)
            if sender == CALLBACK:
                return found
            if sender == REGISTRY and opcode == 0:
                name, length = struct.unpack("=II", body[:8])
                found[body[8:8 + length - 1].decode()] = name

    def _event(self, opcode, *values):
        now = time.monotonic_ns() // 1_000_000 & 0xFFFFFFFF
        self._send(POINTER, opcode, struct.pack(f"={1 + len(values)}I", now, *values))
        self._send(POINTER, 4)
        time.sleep(0.05)

    def move(self, x, y):
        self._event(1, x, y, *self.size)

    def click(self, x, y):
        """Moves in two steps, as a hand does, then presses and lets go."""
        self.move(x - 2, y - 2)
        self.move(x, y)
        self._event(2, BUTTON_LEFT, 1)
        self._event(2, BUTTON_LEFT, 0)

    def close(self):
        self.socket.close()
