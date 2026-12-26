# For now: what does Android 17 do with the forecast on a locked phone, and with the wallpaper's colours?
import pathlib, re, sys, time
source = pathlib.Path("android/tools/emulator-smoke.py").read_text()
exec(source[: source.rindex("\nmain()")])

def say(what, command):
    print(f"TRY {what}:\n" + "\n".join("TRY   " + line[:260] for line in shell(command).splitlines()[:60]), flush=True)

def locked(name):
    shell("cmd statusbar collapse; input keyevent SLEEP")
    time.sleep(8)
    shell("input keyevent WAKEUP")
    time.sleep(4)
    picture(name)
    shell("input swipe 540 1700 540 500 200; ")
    time.sleep(2)
    shell("input text 1234; input keyevent ENTER")
    time.sleep(4)

OUT.mkdir(parents=True, exist_ok=True)
shell(f"pm clear {APP}; pm grant {APP} android.permission.POST_NOTIFICATIONS")
start()
arrive()
print("TRY accents at first", accents(), flush=True)
# Up to the point where it is promoted, without opening the shade.
body = source[source.index("def a_moment_on_the_lock_screen"):source.index('    shell("cmd statusbar expand-notifications")')]
exec(body)
try:
    a_moment_on_the_lock_screen()
except Lost as why:
    print("TRY lost", why)
say("lock settings", "settings list secure | grep -iE 'lock_?screen|keyguard|notification|user_setup'; settings get global device_provisioned")
say("record", f"dumpsys notification --noredact | grep 'NotificationRecord.*{APP}' -A 45")
shell("cmd notification post -S bigtext -t Plain plain 'An ordinary one from the shell'")
shell("locksettings set-pin 1234")
locked("a-shade-not-opened")
shell("cmd statusbar expand-notifications"); time.sleep(3)
locked("b-shade-opened-before")
shell("settings put secure lock_screen_show_only_unseen_notifications 0"); locked("c-seen-allowed")
shell("settings put secure lock_screen_show_silent_notifications 1"); locked("d-silent-allowed")
shell("settings put secure lock_screen_show_notifications 1; settings put secure lock_screen_allow_private_notifications 1"); locked("e-all-allowed")
say("lock settings after", "settings list secure | grep -iE 'lock_?screen'")
shell("locksettings clear --old 1234; wm dismiss-keyguard")
adb("logcat", "-c")
try:
    wear_the_sky()
except Lost as why:
    print("TRY lost", why)
say("theme log", "logcat -d | grep -iE 'ThemeOverlay|WallpaperColors|onColorsChanged|notifyColors|SkyWallpaper|WallpaperManagerService'")
say("wallpaper", "dumpsys wallpaper")
say("theme state", "dumpsys activity service com.android.systemui/.SystemUIService ThemeOverlayController")
shell("""settings put secure theme_customization_overlay_packages '{"android.theme.customization.system_palette":"FF3D00","android.theme.customization.color_source":"preset"}'""")
time.sleep(10); print("TRY accents with a red preset", accents(), flush=True)
shell("""settings put secure theme_customization_overlay_packages '{"android.theme.customization.color_source":"home_wallpaper"}'""")
time.sleep(10); print("TRY accents from the wallpaper", accents(), flush=True)
shell("input keyevent HOME"); picture("f-home")
