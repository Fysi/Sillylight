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


def find(words, seconds=30, exactly=False):
    """Waits for a node with these words in it."""
    until = time.time() + seconds
    while True:
        seen = screen()
        for text, bounds in seen:
            if words == text or words in text and not exactly:
                return bounds
        if time.time() > until:
            picture("lost")
            raise SystemExit(f"'{words}' never came. On the screen: {[text for text, _ in seen]}\n{adb('logcat', '-d', '-b', 'crash')}")
        time.sleep(1)


def tap(words, exactly=False):
    left, top, right, bottom = find(words, exactly=exactly)
    shell(f"input tap {(left + right) // 2} {(top + bottom) // 2}")


def scroll_to(words):
    """Moves the page up until these words are well clear of the bar at the bottom."""
    width, height = (int(x) for x in re.findall(r"(\d+)x(\d+)", shell("wm size"))[-1])
    for _ in range(12):
        if any(words in text and bounds[3] < height * 0.85 for text, bounds in screen()):
            return
        shell(f"input swipe {width // 2} {height * 8 // 10} {width // 2} {height * 5 // 10} 600")
    find(words, seconds=0)


def picture(name):
    time.sleep(1.5)
    (OUT / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", text=False))
    print(f"{name}: {' | '.join(text for text, _ in screen())}", flush=True)


def start():
    print(re.findall(r"(?:Status|LaunchState|TotalTime): \S+", shell(f"am start -W -n {APP}/app.sillylight.MainActivity")), flush=True)


def frames(what):
    """Prints how long each frame took since the last call. An emulator draws without a graphics chip, so compare runs, not phones."""
    said = re.findall(r"(Janky frames|50th percentile|90th percentile|99th percentile): (.+)", shell(f"dumpsys gfxinfo {APP}"))
    print(f"frames of {what}: {dict(said[:4])}", flush=True)
    shell(f"dumpsys gfxinfo {APP} reset")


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

    tap("Not now")
    left, top, right, _ = find("The hours ahead.")
    y = top + 100
    shell(f"input motionevent DOWN {left + 60} {y}")
    for step in range(1, 9):
        shell(f"input motionevent MOVE {left + 60 + step * (right - left) // 20} {y}")
    picture("04-dragged")
    shell(f"input motionevent UP {(left + right) // 2} {y}")
    frames("Now")

    tap("Patch")
    tap("Try it on the Royal Observatory")
    find("Under the cross", seconds=60)
    picture("05-pin")
    tap("This is the spot")
    find("the sun over your skyline", seconds=60)
    picture("06-patch")
    tap("Play the day")
    time.sleep(8)
    frames("the day on a patch")
    scroll_to("Put the chair")
    picture("06-patch-chair")

    tap("Moments")
    find("New Year's Day")
    picture("07-moments")
    tap("New Year's Day")
    find("What is it?")
    scroll_to("Watch it")
    tap("Watch it")
    find("stay dry")
    picture("08-moment")
    scroll_to("Tell me")
    tap("Tell me")
    find("send you notifications")
    tap("Allow", exactly=True)
    find("stay dry")
    if "granted=true" not in shell(f"dumpsys package {APP} | grep POST_NOTIFICATIONS"):
        raise SystemExit("it may not notify, although we said yes")
    # Sooner than Android would, but the same job that asks for news in the background.
    print(shell(f"dumpsys jobscheduler | grep -A2 'JOB.*{APP}' | head -12"), flush=True)

    tap("Receipts")
    find("SILLYLIGHT")
    picture("09-receipts")

    print("dark, with double text")
    shell("cmd uimode night yes; settings put system font_scale 2.0")
    find("SILLYLIGHT")
    tap("Now")
    find("Greenwich")
    picture("10-dark-large")
    shell("cmd uimode night no; settings put system font_scale 1.0")

    print("on its side")
    shell("settings put system accelerometer_rotation 0; settings put system user_rotation 1")
    find("Greenwich")
    picture("11-sideways")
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
    find("the sun over your skyline")
    picture("12-again")

    crashes = adb("logcat", "-d", "-b", "crash")
    if APP in crashes or not shell(f"pidof {APP}").strip():
        raise SystemExit(f"it crashed\n{crashes}")
    print("It got through without a crash.")


main()
