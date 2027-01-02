"""python test_models.py: what came down broken is fetched again, and never kept."""

import hashlib
import http.server
import os
import tempfile
import threading

import models

GOOD = b"a good model" * 1000
SHA = hashlib.sha256(GOOD).hexdigest()
served = []


class Site(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        served.append(self.path)
        good = self.path == "/good" or (self.path == "/once" and served.count("/once") > 1)
        body = GOOD if good else GOOD[:-1] + b"?"
        self.send_response(200)
        self.send_header("content-length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *_):
        pass


site = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Site)
threading.Thread(target=site.serve_forever, daemon=True).start()
at = f"http://127.0.0.1:{site.server_port}/"
with tempfile.TemporaryDirectory() as tmp:
    for name, asked in [("good", 1), ("once", 2)]:
        path = models.address(at + name, name, len(GOOD), SHA, tmp)
        assert open(path, "rb").read() == GOOD and served.count("/" + name) == asked, served
        models.address(at + name, name, len(GOOD), SHA, tmp)
        assert served.count("/" + name) == asked, "what is there is not fetched again"
    try:
        models.address(at + "never", "never", len(GOOD), SHA, tmp)
        raise AssertionError("a broken file was kept")
    except SystemExit:
        pass
    assert sorted(os.listdir(tmp)) == ["good", "once"]
for m in models.listed():
    assert {"id", "name", "use", "licence", "files"} <= m.keys() and ("repo" in m) != ("url" in m), m["id"]
    assert all(len(f[2]) == 64 and f[1] > 0 for f in m["files"]), m["id"]
print("ok")
