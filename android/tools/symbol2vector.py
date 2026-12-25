#!/usr/bin/env python3
"""Turn Material Symbols SVGs (npm @material-symbols/svg-400, Apache-2.0) into vector drawables.

usage: symbol2vector.py <svg dir> <drawable dir> name[=svg-name] ...
"""
import re
import sys
from pathlib import Path

TEMPLATE = """<vector xmlns:android="http://schemas.android.com/apk/res/android"
    android:width="24dp"
    android:height="24dp"
    android:viewportWidth="960"
    android:viewportHeight="960"{mirror}
    android:tint="?android:attr/textColorPrimary">
    <group android:translateY="960">
        <path
            android:fillColor="#FF000000"
            android:pathData="{path}" />
    </group>
</vector>
"""


def convert(svg: str, mirror: bool) -> str:
    if 'viewBox="0 -960 960 960"' not in svg:
        sys.exit("unexpected viewBox")
    paths = re.findall(r'<path d="([^"]+)"', svg)
    if len(paths) != 1:
        sys.exit("expected exactly one path")
    return TEMPLATE.format(path=paths[0], mirror='\n    android:autoMirrored="true"' if mirror else "")


def main() -> None:
    source, target = Path(sys.argv[1]), Path(sys.argv[2])
    for item in sys.argv[3:]:
        name, _, svg_name = item.partition("=")
        svg = (source / f"{svg_name or name}.svg").read_text()
        (target / f"ic_{name}.xml").write_text(convert(svg, mirror=name.startswith("arrow")))


main()
