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


class Lost(Exception):
    pass


def adb(*command, text=True):
    done = subprocess.run(["adb", *command], capture_output=True, text=text, timeout=60)
    return done.stdout


def shell(command):
    return adb("shell", command)


def screen():
    """What is on the screen: the words of each node, and where it is."""
    for _ in range(10):
        if "dumped to" in shell("uiautomator dump /sdcard/screen.xml 2>&1"):
            try:
                nodes = ET.fromstring(shell("cat /sdcard/screen.xml")).iter("node")
            except ET.ParseError:  # Empty while the phone is busy.
                time.sleep(1)
                continue
            words = [(n.get("text") or n.get("content-desc"), [int(x) for x in re.findall(r"-?\d+", n.get("bounds"))]) for n in nodes]
            return [(w, b) for w, b in words if w]
        time.sleep(1)
    raise Lost("nobody can read the screen")


def find(words, seconds=30, exactly=False):
    """Waits for a node with these words in it."""
    until = time.time() + seconds
    while True:
        seen = screen()
        for text, bounds in seen:
            if words == text or words in text and not exactly:
                return bounds
        if time.time() > until:
            picture("lost-" + re.sub(r"\W+", "-", words[:16]))
            raise Lost(f"'{words}' never came")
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


def picture(name, words=True):
    time.sleep(1.5)
    (OUT / f"{name}.png").write_bytes(adb("exec-out", "screencap", "-p", text=False))
    print(name, " | ".join(text for text, _ in screen()) if words else "", sep=": ", flush=True)


def start():
    said = shell(f"am start -W -n {APP}/app.sillylight.MainActivity 2>&1")
    print(re.findall(r"(?:Status|LaunchState|TotalTime): \S+", said) or said, flush=True)


def frames(what):
    """Prints how long each frame took since the last call. An emulator draws without a graphics chip, so compare runs, not phones."""
    said = re.findall(r"(Janky frames|50th percentile|90th percentile|99th percentile): (.+)", shell(f"dumpsys gfxinfo {APP}"))
    print(f"frames of {what}: {dict(said[:4])}", flush=True)
    shell(f"dumpsys gfxinfo {APP} reset")


def arrive():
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


def drag_the_day():
    scroll_to("Not now")
    tap("Not now")
    for _ in range(4):  # Back to the top.
        shell("input swipe 500 900 500 1700 200")
    left, top, right, _ = find("The hours ahead.")
    y = top + 100
    shell(f"input motionevent DOWN {left + 60} {y}")
    for step in range(1, 9):
        shell(f"input motionevent MOVE {left + 60 + step * (right - left) // 20} {y}")
    picture("04-dragged", words=False)  # With a finger on it, it is never still.
    shell(f"input motionevent UP {(left + right) // 2} {y}")
    frames("Now")


def make_a_patch():
    tap("Patch")
    find("Try it on the Royal Observatory")
    picture("05-start")  # With Android's own button for the exact position, which no test on a computer can draw.
    tap("Try it on the Royal Observatory")
    find("Under the cross", seconds=60)
    picture("05-pin")
    tap("This is the spot")
    find("the sun over your skyline", seconds=60)
    picture("06-patch")
    tap("Play the day")
    time.sleep(8)
    frames("the day on a patch")
    # The screen can only be read when it keeps still for a moment, and without a graphics chip the sky never does.
    shell("settings put global animator_duration_scale 0")
    scroll_to("Put the chair")
    picture("07-chair")


def watch_a_moment():
    tap("Moments")
    find("New Year's Day")
    picture("08-moments")
    tap("Watch it")
    find("Shall we tell you?")
    scroll_to("Tell me")
    picture("09-moment")
    tap("Tell me")
    find("send you notifications")
    until = time.time() + 30
    while not (button := [text for text, _ in screen() if text in ("Allow", "ALLOW")]) and time.time() < until:
        time.sleep(1)
    tap(button[0] if button else "Allow", exactly=True)  # Which of the two depends on the phone.
    scroll_to("Stop watching")
    if "granted=true" not in shell(f"dumpsys package {APP} | grep POST_NOTIFICATIONS"):
        raise Lost("it may not notify, although we said yes")
    print(shell(f"dumpsys jobscheduler | grep -A2 'JOB.*{APP}' | head -12"), flush=True)


def read_the_receipts():
    tap("Receipts")
    find("SILLYLIGHT")
    picture("10-receipts")


def dark_and_large():
    shell("cmd uimode night yes; settings put system font_scale 2.0")
    time.sleep(3)
    tap("Now")
    find("Greenwich")
    picture("11-dark-large")
    shell("cmd uimode night no; settings put system font_scale 1.0")
    time.sleep(3)


def on_its_side():
    shell("settings put system accelerometer_rotation 0; settings put system user_rotation 1")
    time.sleep(3)
    find("Greenwich")
    picture("12-sideways")
    shell("settings put system user_rotation 0")
    time.sleep(3)


def killed_and_opened_again():
    shell("input keyevent HOME")
    time.sleep(3)
    shell(f"am kill {APP}")
    if shell(f"pidof {APP}").strip():
        raise Lost("it was not killed, so this proves nothing")
    start()
    find("Royal Observatory, Greenwich")
    tap("Patch")
    find("the sun over your skyline")
    picture("13-again")


def a_moment_on_the_lock_screen():
    """Saves one that is on today, from 10am. The invented clock starts at 9:12, so it is less than an hour away."""
    tap("Moments")
    time.sleep(2)
    if any(text == "Back" for text, _ in screen()):  # The tab still shows the moment from before.
        tap("Back", exactly=True)
        find("Moments")
    scroll_to("Another day")
    tap("Another day")
    find("What is it?")
    tap("What is it?")
    shell("input text Barbecue")
    shell("input keyevent BACK")  # The keyboard.
    scroll_to("Change the day")
    tap("Change the day")
    tap("December 25, 2026")  # Not "Today": the calendar calls the emulator's own day that.
    tap("Done")
    find("Fri 25 Dec")
    scroll_to("Watch it")
    tap("Watch it")
    find("13 of 18")
    until = time.time() + 60
    while "PROMOTED_ONGOING" not in shell(f"dumpsys notification | grep 'NotificationRecord.*{APP}' -A 12"):
        if time.time() > until:
            print(shell(f"dumpsys notification | grep '{APP}' | head -20"), flush=True)
            raise Lost("Android did not promote it")
        time.sleep(2)
    shell("locksettings set-pin 1234; input keyevent SLEEP")  # Without a PIN it never locks.
    try:
        time.sleep(8)
        shell("input keyevent WAKEUP")
        find("Dry for the new bike")
        picture("14-live-locked")
    finally:
        shell("locksettings clear --old 1234; wm dismiss-keyguard")
        time.sleep(3)
    shell("cmd statusbar expand-notifications")
    find("Stop showing")
    find("Forecast from 6am")
    picture("15-live-shade")
    shell("cmd statusbar collapse")


def accents():
    """Three of the colours that Android offers to every app. It works them out from the wallpaper."""
    return [shell(f"cmd overlay lookup android android:color/system_accent{n}_600").strip() for n in (1, 2, 3)]


def wear_the_sky():
    """Only the system can set a wallpaper, and its buttons differ between versions of Android."""
    # What a phone has once somebody has chosen its colours from the wallpaper. A new emulator has chosen nothing.
    shell("""settings put secure theme_customization_overlay_packages '{"android.theme.customization.color_source":"home_wallpaper"}'""")
    time.sleep(8)
    before = accents()
    shell(
        "am start -a android.service.wallpaper.CHANGE_LIVE_WALLPAPER"
        f" --ecn android.service.wallpaper.extra.LIVE_WALLPAPER_COMPONENT {APP}/app.sillylight.wallpaper.SkyWallpaper"
    )
    time.sleep(5)
    picture("16-wallpaper-preview")
    buttons = ("home and lock screens", "home screen and lock screen", "set wallpaper", "next", "apply", "set")
    for _ in range(6):
        if re.search(r"mWallpaperComponent=\S*SkyWallpaper", shell("dumpsys wallpaper")):  # A preview is listed there too.
            break
        seen = {text.lower(): text for text, _ in screen()}
        button = next((seen[words] for words in buttons if words in seen), None)
        if button:
            tap(button, exactly=True)
        time.sleep(3)
    else:
        raise Lost("the system did not set it")
    shell("settings put global animator_duration_scale 1; input keyevent HOME")
    find("Chrome")
    time.sleep(8)  # It moves for a few seconds when it appears.
    picture("17-home-screen")
    # Android takes new colours while nobody is using the phone.
    shell("input keyevent SLEEP")
    time.sleep(5)
    shell("input keyevent WAKEUP; wm dismiss-keyguard")
    time.sleep(5)
    after = accents()
    print("colours of the phone:", before, "and with the sky:", after, flush=True)
    if after == before:
        raise Lost("the phone did not take the colours of the sky")
    start()
    tap("Now", exactly=True)
    find("The hours ahead.")
    picture("18-in-its-colours")


def main():
    OUT.mkdir(parents=True, exist_ok=True)
    shell(f"pm clear {APP}; settings put global animator_duration_scale 1")
    adb("logcat", "-c")
    start()
    lost = []
    # Each goes on even if the one before lost its way, so that one run tells everything.
    for part in (arrive, drag_the_day, make_a_patch, watch_a_moment, read_the_receipts, dark_and_large, on_its_side, killed_and_opened_again, a_moment_on_the_lock_screen, wear_the_sky):
        try:
            part()
            print(f"ok    {part.__name__}", flush=True)
        except Lost as why:
            lost.append(part.__name__)
            print(f"ERROR {part.__name__}: {why}", flush=True)
    crashes = adb("logcat", "-d", "-b", "crash")
    if APP in crashes or not shell(f"pidof {APP}").strip():
        raise SystemExit(f"it crashed\n{crashes}")
    if lost:
        raise SystemExit(f"it did not crash, but lost its way in: {', '.join(lost)}")
    print("It got through without a crash.")


main()
