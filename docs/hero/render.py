"""Render docs/hero/index.html to PNG: the README hero at 2x (2560x1280), the GitHub social
preview (1280x640) and a square avatar (1280x1280, the vessel alone). Serves the folder over
HTTP (fetch() and ES modules refuse file://) and drives the system Chromium through Playwright.

    uv run --with playwright python docs/hero/render.py [out-dir]   # default: media-src/
"""

import functools
import http.server
import pathlib
import sys
import threading

from playwright.sync_api import sync_playwright

HERE = pathlib.Path(__file__).resolve().parent
OUT = pathlib.Path(sys.argv[1] if len(sys.argv) > 1 else HERE.parent.parent / "media-src")
OUT.mkdir(parents=True, exist_ok=True)

handler = functools.partial(http.server.SimpleHTTPRequestHandler, directory=str(HERE))
server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
url = f"http://127.0.0.1:{server.server_address[1]}/index.html"

with sync_playwright() as p:
    browser = p.chromium.launch(
        executable_path="/usr/bin/chromium",
        args=["--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"],
    )
    for scale, width, query, name in (
        (2, 1280, "", "kinda-mid-hero.png"),
        (1, 1280, "", "kinda-mid-social.png"),
        (2, 640, "?square", "kinda-mid-avatar.png"),
    ):
        page = browser.new_page(viewport={"width": width, "height": 640}, device_scale_factor=scale)
        errors = []
        page.on("pageerror", lambda e: errors.append(str(e)))
        page.on("console", lambda m: m.type == "error" and errors.append(m.text))
        page.goto(url + query)
        page.wait_for_function("window.__heroReady === true", timeout=120_000)
        if errors:
            sys.exit("page errors:\n" + "\n".join(errors))
        page.locator("#stage").screenshot(path=str(OUT / name))
        print(OUT / name)
        page.close()
    browser.close()
server.shutdown()
