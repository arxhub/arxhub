#!/usr/bin/env python3
"""Drive physical Android keys and verify clipboard in a second app on a scratch AVD."""

import argparse
import io
import json
import os
import subprocess as sp
import tarfile
import tempfile
import time
import uuid
import zipfile
from pathlib import Path
import sys

sys.dont_write_bytecode = True
from clipboard_fixture import APP, FIRST, EXTERNAL, envelope, saved_text


parser = argparse.ArgumentParser(description=__doc__)
parser.add_argument("serial", help="dedicated test emulator serial, data will be reset")
parser.add_argument("apk", type=Path)
args = parser.parse_args()
if not args.serial.startswith("emulator-"):
    parser.error("specify a dedicated disposable emulator")
package = "org.arxhub.slintdemo"
probe = "org.arxhub.keyprobe"


def adb(*words, **kwargs):
    return sp.check_output(["adb", "-s", args.serial, *words], **kwargs)


def shell(*words):
    return adb("shell", *words).decode().strip()


def build_probe(temp):
    sdk = Path(os.environ.get("ANDROID_HOME") or os.environ["ANDROID_SDK_ROOT"])
    platform = max(
        sdk.glob("platforms/android-*/android.jar"),
        key=lambda p: int(p.parent.name.split("-")[-1]),
    )
    tools = max(
        sdk.glob("build-tools/[0-9]*"),
        key=lambda p: tuple(int(n) for n in p.name.split(".")),
    )
    manifest = temp / "AndroidManifest.xml"
    manifest.write_text(
        f'<manifest xmlns:android="http://schemas.android.com/apk/res/android" package="{probe}"><uses-sdk android:minSdkVersion="28" android:targetSdkVersion="32"/><application android:debuggable="true"><activity android:name=".ClipboardProbe" android:exported="true"/></application></manifest>'
    )
    apk = temp / "probe.apk"
    classes = temp / "classes"
    classes.mkdir()
    sp.check_call(
        [tools / "aapt2", "link", "-I", platform, "--manifest", manifest, "-o", apk]
    )
    sp.check_call(
        [
            "javac",
            "--release",
            "8",
            "-classpath",
            platform,
            "-d",
            classes,
            Path(__file__).with_name("ClipboardProbe.java"),
        ]
    )
    sp.check_call(
        [
            tools / "d8",
            "--min-api",
            "28",
            "--lib",
            platform,
            "--output",
            temp,
            *classes.rglob("*.class"),
        ]
    )
    with zipfile.ZipFile(apk, "a") as z:
        z.write(temp / "classes.dex", "classes.dex")
    sp.check_call(
        [
            tools / "apksigner",
            "sign",
            "--ks",
            Path.home() / ".android/debug.keystore",
            "--ks-key-alias",
            "androiddebugkey",
            "--ks-pass",
            "pass:android",
            apk,
        ]
    )
    return apk


def clipboard(value=None):
    token = str(uuid.uuid4())
    words = ["am", "start", "-n", probe + "/.ClipboardProbe", "--es", "token", token]
    if value is not None:
        words += ["--es", "write", "'" + value + "'"]
    shell(*words)
    for _ in range(50):
        time.sleep(0.15)
        output = adb("exec-out", "run-as", probe, "cat", "files/result").decode()
        if output.startswith(token + "\n"):
            time.sleep(0.35)
            return output.split("\n", 1)[1]
    raise AssertionError("external Android clipboard observer did not obtain focus")


class HardwareKeyboard:
    scancodes = {"a": 30, "c": 46, "x": 45, "v": 47, "s": 31}

    def __enter__(self):
        self.process = sp.Popen(
            ["adb", "-s", args.serial, "shell", "uinput", "-"], stdin=sp.PIPE
        )
        self.emit(
            command="register",
            name="Arx Test Keyboard",
            vid=0x18D1,
            pid=0x2001,
            bus="usb",
            configuration=[
                {"type": 100, "data": [1]},
                {"type": 101, "data": [29, *self.scancodes.values()]},
            ],
        )
        for _ in range(50):
            if "Arx Test Keyboard" in shell("getevent", "-pl"):
                return self
            time.sleep(0.1)
        self.__exit__()
        raise AssertionError("The test USB keyboard was not enumerated")

    def __exit__(self, *_):
        self.process.stdin.close()
        assert self.process.wait(timeout=5) == 0

    def emit(self, **fields):
        self.process.stdin.write(json.dumps({"id": 1, **fields}).encode() + b"\n")
        self.process.stdin.flush()

    def chord(self, letter):
        scan = self.scancodes[letter]

        def key(code, value):
            self.emit(command="inject", events=[1, code, value, 0, 0, 0])

        key(29, 1)
        key(scan, 1)
        time.sleep(0.07)
        key(scan, 0)
        key(29, 0)
        time.sleep(0.2)


def tap(x, y):
    shell("input", "tap", str(x), str(y))
    time.sleep(0.3)


def snapshot():
    return saved_text(adb("exec-out", "run-as", package, "cat", "files/workspace.json"))


with tempfile.TemporaryDirectory() as work, HardwareKeyboard() as keyboard:
    keys = keyboard.chord
    temp = Path(work)
    adb("install", "-r", str(args.apk))
    adb("install", "-r", str(build_probe(temp)))
    shell("pm", "clear", package)
    shell("wm", "size", "780x1688")
    shell("wm", "density", "320")
    shell("input", "keyevent", "KEYCODE_WAKEUP")
    shell("wm", "dismiss-keyguard")
    shell("settings", "put", "secure", "show_ime_with_hard_keyboard", "1")
    seed = envelope().encode()
    tar = io.BytesIO()
    with tarfile.open(fileobj=tar, mode="w") as archive:
        info = tarfile.TarInfo("files/workspace.json")
        info.size = len(seed)
        archive.addfile(info, io.BytesIO(seed))
    adb("exec-in", "run-as", package, "tar", "-xf", "-", input=tar.getvalue())
    assert clipboard("Before copy") == "Before copy"
    shell("am", "start", "-W", "-n", package + "/android.app.NativeActivity")
    time.sleep(2)
    tap(195, 322)  # Note in the mobile tree.
    shell("input", "motionevent", "DOWN", "134", "258")  # Hold "native" before the editor has focus.
    time.sleep(0.8)
    shell("input", "motionevent", "UP", "134", "258")
    time.sleep(0.4)
    keys("c")
    assert clipboard() == "native", "The first long press should select the touched word"
    tap(340, 245)
    assert "mInputShown=true" in shell("dumpsys", "input_method"), "IME did not open"
    keys("a")
    keys("c")
    if output := os.environ.get("ARX_TEST_PNG"):
        Path(output).write_bytes(adb("exec-out", "screencap", "-p"))
    observed = clipboard()
    assert observed == FIRST, f"Android copy: {observed!r}"
    tap(340, 245)
    keys("a")
    keys("x")
    keys("s")
    assert snapshot() == "", f"Android cut left {snapshot()!r}"
    assert clipboard() == FIRST
    assert clipboard(EXTERNAL) == EXTERNAL
    tap(340, 245)
    keys("v")
    keys("s")
    assert snapshot() == EXTERNAL, f"Android paste: {snapshot()!r}"
    print(
        "Android NativeActivity: Ctrl+A/C/X/V/S, independent foreground ClipboardManager and persisted note passed"
    )
