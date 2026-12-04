#!/usr/bin/env python3
"""Run on a private X11 server, with GTK4, XTest, xprop and a built arx-demo."""

import ctypes as C
import os
import re
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GLib, Gtk

Gtk.init()
sys.dont_write_bytecode = True
from clipboard_fixture import APP, FIRST, EXTERNAL, envelope, saved_text


def pulse():
    while GLib.MainContext.default().iteration(False):
        pass
    time.sleep(0.025)


def until(fn, expected=None, seconds=8):
    end = time.monotonic() + seconds
    last = None
    while time.monotonic() < end:
        pulse()
        last = fn()
        if expected is None:
            if last:
                return last
        elif last == expected:
            return last
    raise AssertionError(f"expected {expected!r}, last observed {last!r}")


x = C.CDLL("libX11.so.6")
xt = C.CDLL("libXtst.so.6")
ptr, ulong, integer = C.c_void_p, C.c_ulong, C.c_int


def api(name, args, result=integer):
    fn = getattr(xt if name.startswith("XTest") else x, name)
    fn.argtypes, fn.restype = args, result
    return fn


display = api("XOpenDisplay", [C.c_char_p], ptr)(None)
assert display, "A private DISPLAY must be running"
root = api("XDefaultRootWindow", [ptr], ulong)(display)
name_to_sym = api("XStringToKeysym", [C.c_char_p], ulong)
keycode = api("XKeysymToKeycode", [ptr, ulong], C.c_ubyte)
key = api("XTestFakeKeyEvent", [ptr, C.c_uint, integer, ulong])
move = api("XTestFakeMotionEvent", [ptr, integer, integer, integer, ulong])
button = api("XTestFakeButtonEvent", [ptr, C.c_uint, integer, ulong])
flush = api("XSync", [ptr, integer])
clipboard_display = Gdk.Display.open(os.environ["DISPLAY"])
clipboard = clipboard_display.get_clipboard()


def read_clipboard():
    captured = []

    def read(source, result):
        try:
            captured.append(source.read_text_finish(result))
        except GLib.Error:
            captured.append(None)

    clipboard.read_text_async(None, read)
    until(lambda: len(captured))
    return captured[0]


def find_window(pid):
    children = C.POINTER(ulong)()
    root_id, parent, count = ulong(), ulong(), C.c_uint()
    api(
        "XQueryTree",
        [
            ptr,
            ulong,
            C.POINTER(ulong),
            C.POINTER(ulong),
            C.POINTER(C.POINTER(ulong)),
            C.POINTER(C.c_uint),
        ],
    )(
        display,
        root,
        C.byref(root_id),
        C.byref(parent),
        C.byref(children),
        C.byref(count),
    )
    windows = list(children[: count.value]) if count.value else []
    if children:
        api("XFree", [ptr])(children)
    clients = sp.check_output(["xprop", "-root", "_NET_CLIENT_LIST"], text=True)
    windows.extend(int(win, 16) for win in re.findall(r"0x[0-9a-f]+", clients))
    for window in windows:
        props = sp.check_output(["xprop", "-id", hex(window), "_NET_WM_PID"], text=True)
        if props.rstrip().endswith(f"= {pid}"):
            return window


def chord(letter):
    modifier = keycode(display, name_to_sym(b"Control_L"))
    ordinary = (
        letter
        if isinstance(letter, int)
        else keycode(display, name_to_sym(letter.encode()))
    )
    for code, down in [(modifier, 1), (ordinary, 1), (ordinary, 0), (modifier, 0)]:
        assert key(display, code, down, 0)
        flush(display, 0)
        time.sleep(0.035)
    flush(display, 0)
    for _ in range(5):
        pulse()


def cyrillic_copy():
    # This optional layout check is for a disposable X server. Restore all original
    # keysym levels, even if an assertion fails during the native clipboard read.
    physical = keycode(display, name_to_sym(b"c"))
    levels = integer()
    raw = api(
        "XGetKeyboardMapping",
        [ptr, C.c_ubyte, integer, C.POINTER(integer)],
        C.POINTER(ulong),
    )(display, physical, 1, C.byref(levels))
    original = (ulong * levels.value)(*raw[: levels.value])
    api("XFree", [ptr])(raw)
    symbols = (ulong * 2)(name_to_sym(b"Cyrillic_es"), name_to_sym(b"Cyrillic_ES"))
    change = api(
        "XChangeKeyboardMapping", [ptr, integer, integer, C.POINTER(ulong), integer]
    )
    try:
        change(display, physical, 2, symbols, 1)
        flush(display, 0)
        fresh = x.XOpenDisplay(None)
        try:
            assert (
                api("XkbKeycodeToKeysym", [ptr, C.c_ubyte, integer, integer], ulong)(
                    fresh, physical, 0, 0
                )
                == symbols[0]
            )
        finally:
            api("XCloseDisplay", [ptr])(fresh)
        clipboard.set("Layout sentinel")
        chord(physical)
        until(read_clipboard, FIRST)
    finally:
        change(display, physical, levels.value, original, 1)
        flush(display, 0)


with tempfile.TemporaryDirectory() as work:
    snapshot = Path(work) / "workspace.json"
    snapshot.write_text(envelope())
    binary = sys.argv[1] if len(sys.argv) > 1 else APP.parent / "target/debug/arx-demo"
    env = dict(
        os.environ,
        ARX_DEMO_DIR=work,
        WINIT_UNIX_BACKEND="x11",
        SLINT_BACKEND="winit-femtovg",
        SLINT_SCALE_FACTOR="1",
    )
    env.pop("WAYLAND_DISPLAY", None)
    child = sp.Popen([binary], env=env)
    try:
        window = until(lambda: find_window(child.pid))
        api("XResizeWindow", [ptr, ulong, C.c_uint, C.c_uint])(
            display, window, 1060, 740
        )
        api("XSetInputFocus", [ptr, ulong, integer, ulong])(display, window, 2, 0)
        flush(display, 0)
        time.sleep(0.6)
        xpos, ypos, sub = integer(), integer(), ulong()
        api(
            "XTranslateCoordinates",
            [
                ptr,
                ulong,
                ulong,
                integer,
                integer,
                C.POINTER(integer),
                C.POINTER(integer),
                C.POINTER(ulong),
            ],
        )(display, window, root, 418, 188, C.byref(xpos), C.byref(ypos), C.byref(sub))

        def focus():
            move(display, -1, xpos.value, ypos.value, 0)
            button(display, 1, 1, 0)
            button(display, 1, 0, 0)
            flush(display, 0)
            time.sleep(0.12)
            api("XSetInputFocus", [ptr, ulong, integer, ulong])(display, window, 2, 0)
            flush(display, 0)
            focused, mode = ulong(), integer()
            api("XGetInputFocus", [ptr, C.POINTER(ulong), C.POINTER(integer)])(
                display, C.byref(focused), C.byref(mode)
            )
            assert focused.value == window, (
                f"X server focus moved to {hex(focused.value)} (app {hex(window)})"
            )

        focus()
        chord("a")
        chord("c")
        if output := os.environ.get("ARX_TEST_PNG"):
            sp.run(["magick", "import", "-window", hex(window), output], check=True)
        until(read_clipboard, FIRST)
        if os.environ.get("ARX_TEST_RUSSIAN_C"):
            cyrillic_copy()
            print("X11 physical KeyC copied with Cyrillic keysym on the server")
        chord("x")
        chord("s")
        until(lambda: saved_text(snapshot.read_text()), "")
        until(read_clipboard, FIRST)
        clipboard.set(EXTERNAL)
        focus()
        chord("v")
        chord("s")
        until(lambda: saved_text(snapshot.read_text()), EXTERNAL)
        print(
            "Linux X11 native binary: physical Ctrl+A/C/X/V/S, independent GTK system clipboard and saved note passed"
        )
    finally:
        child.terminate()
        child.wait(timeout=10)
