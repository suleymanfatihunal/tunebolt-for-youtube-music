"""dmgbuild ayarları: pencere açılınca solda uygulama, sağda Applications klasörü durur."""

import os

app = defines["app"]  # noqa: F821 (dmgbuild verir)
here = defines["here"]  # noqa: F821

format = "ULMO"
filesystem = "HFS+"
files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(app, "Contents/Resources/icon.icns")
background = os.path.join(here, "background.png")
default_view = "icon-view"
window_rect = ((200, 160), (640, 400))
icon_size = 128
text_size = 13
icon_locations = {"TuneBolt.app": (170, 172), "Applications": (470, 172)}
