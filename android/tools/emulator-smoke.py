#!/usr/bin/env python3
"""Walks through the app on a running emulator or phone, as somebody new would, and fails if it crashes or loses its way.

It needs a build on invented weather: ./gradlew installDebug -PsillylightApi=fixtures
Usage: python3 android/tools/emulator-smoke.py FOLDER_FOR_PICTURES
"""

import pathlib
import re
import subprocess
import sys
import time
import xml.etree.ElementTree as ET

APP = "app.sillylight.debug"
OUT = pathlib.Path(sys.argv[1])


def adb(*command, text=True):
    done = subprocess.run(["adb", *command], capture_output=True, text=text, timeout=60)
    return done.stdout


def shell(command):
    return adb("shell", command)


def screen():
    """What is on the screen: the words of each node, and where it is."""
    for _ in range(10):
        if "dumped to" in shell("uiautomator dump /sdcard/screen.xml 2>&1"):
            nodes = ET.fromstring(shell("cat /sdcard/screen.xml")).iter("node")
            words = [(n.get("text") or n.get("content-desc"), [int(x) for x in re.findall(r"-?\d+", n.get("bounds"))]) for n in nodes]
            return [(w, b) for w, b in words if w]
        time.sleep(1)
    raise SystemExit("nobody can read the screen")


def find(words, seconds=30):
    """Waits for a node with these words in it."""
    until = time.time() + seconds
    while True:
        seen = screen()
        for text, bounds in seen:
            if words in text:
                return bounds
        if time.time() > until:
            picture("lost")
            raise SystemExit(f"'{words}' never came. On the screen: {[text for text, _ in seen]}")
        time.sleep(1)


def tap(words):
    left, top, right, bottom = find(words)
    shell(f"input tap {(left + right) // 2} {(top + bottom) // 2}")


def picture(name):
    time.sleep(1.5)
    (OUT / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", text=False))
    print(f"{name}: {' | '.join(text for text, _ in screen())}", flush=True)


def start():
    print(re.findall(r"(?:Status|LaunchState|TotalTime): \S+", shell(f"am start -W -n {APP}/app.sillylight.MainActivity")), flush=True)


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    shell(f"pm clear {APP}")
    adb("logcat", "-c")

    start()
    find("The sky over Greenwich, right now. Where is yours?")
    picture("01-somebody-new")
    tap("Postcode, town or village")
    find("Where to?")
    shell("input text SE10%s8XJ")
    find("SE10 8XJ")
    picture("02-search")
    tap("Royal Observatory, Greenwich")
    find("The last fortnight here")
    picture("03-now")

    left, top, right, _ = find("The hours ahead.")
    y = top + 100
    shell(f"input motionevent DOWN {left + 60} {y}")
    for step in range(1, 9):
        shell(f"input motionevent MOVE {left + 60 + step * (right - left) // 20} {y}")
    picture("04-dragged")
    shell(f"input motionevent UP {(left + right) // 2} {y}")

    tap("Patch")
    tap("Try it on the Royal Observatory")
    find("Under the cross", seconds=60)
    picture("05-pin")
    tap("This is the spot")
    find("Put the chair", seconds=60)
    picture("06-patch")

    tap("Moments")
    find("New Year")
    picture("07-moments")
    tap("Receipts")
    find("SILLYLIGHT")
    picture("08-receipts")

    print("dark, with double text")
    shell("cmd uimode night yes; settings put system font_scale 2.0")
    find("SILLYLIGHT")
    tap("Now")
    find("Greenwich")
    picture("09-dark-large")
    shell("cmd uimode night no; settings put system font_scale 1.0")

    print("on its side")
    shell("settings put system accelerometer_rotation 0; settings put system user_rotation 1")
    find("Greenwich")
    picture("10-sideways")
    shell("settings put system user_rotation 0")
    find("Greenwich")

    print("killed in the background, and opened again")
    shell("input keyevent HOME")
    time.sleep(3)
    shell(f"am kill {APP}")
    if shell(f"pidof {APP}").strip():
        raise SystemExit("it was not killed, so this proves nothing")
    start()
    find("Royal Observatory, Greenwich")
    tap("Patch")
    find("Put the chair")
    picture("11-again")

    crashes = adb("logcat", "-d", "-b", "crash")
    if APP in crashes or not shell(f"pidof {APP}").strip():
        raise SystemExit(f"it crashed\n{crashes}")
    print("It got through without a crash.")


main()
