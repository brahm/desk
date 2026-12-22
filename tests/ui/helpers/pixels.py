# SPDX-FileCopyrightText: 2026 Desk contributors
# SPDX-License-Identifier: GPL-3.0-or-later
"""Reads the colors of a window, for the tests of what the accessibility
tree does not tell: the dark style, and the marks on a page."""

import ctypes

ALL_PLANES = ctypes.c_ulong(-1).value
Z_PIXMAP = 2


def colors(window, x, y, width, height):
    """The colors of a part of the X window `window`, by rows, each as a
    number of the form 0xRRGGBB."""
    x11 = ctypes.CDLL("libX11.so.6")
    x11.XOpenDisplay.restype = ctypes.c_void_p
    x11.XGetImage.restype = ctypes.c_void_p
    x11.XGetImage.argtypes = [ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int,
                              ctypes.c_uint, ctypes.c_uint, ctypes.c_ulong, ctypes.c_int]
    x11.XGetPixel.restype = ctypes.c_ulong
    x11.XGetPixel.argtypes = [ctypes.c_void_p, ctypes.c_int, ctypes.c_int]
    x11.XDestroyImage.argtypes = [ctypes.c_void_p]
    x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
    display = x11.XOpenDisplay(None)
    if not display:
        raise RuntimeError("no X display to read the colors of a window from")
    image = x11.XGetImage(display, int(window), x, y, width, height, ALL_PLANES, Z_PIXMAP)
    if not image:
        x11.XCloseDisplay(display)
        raise RuntimeError(f"cannot read {width}x{height} at {x},{y} of the window {window}")
    try:
        return [[x11.XGetPixel(image, i, j) & 0xFFFFFF for i in range(width)] for j in range(height)]
    finally:
        x11.XDestroyImage(image)
        x11.XCloseDisplay(display)


def light(color):
    """How light a color is, from 0 to 255."""
    return (((color >> 16) & 255) * 299 + ((color >> 8) & 255) * 587 + (color & 255) * 114) // 1000
