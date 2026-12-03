"""serve.py static handling (ADR-0022): with no built UI, `/` is the pointer
page; with web/dist present, `/` serves the SPA. The React floor app (task 006)
lands in web/dist — these tests pin both branches of the static handler."""

import threading
import urllib.request

import pytest

from facty import serve


@pytest.fixture
def server(monkeypatch, tmp_path):
    """A live serve on an ephemeral port. Static paths never touch the client
    factory, so GET / needs no store behind it."""
    monkeypatch.setattr(serve, "WEB_DIST", tmp_path / "dist")
    httpd = serve.ThreadingHTTPServer(("127.0.0.1", 0), serve.make_handler(lambda: None))
    port = httpd.server_address[1]
    threading.Thread(target=httpd.serve_forever, daemon=True).start()
    yield port
    httpd.shutdown()
    httpd.server_close()


def _get(path: str, port: int):
    with urllib.request.urlopen(f"http://127.0.0.1:{port}{path}", timeout=5) as r:
        return r.status, r.read().decode()


def test_pointer_page_when_no_ui_built(server):
    status, body = _get("/", server)
    assert status == 200
    assert "API up" in body
    assert "ADR-0022" in body
    assert "task 006" in body
    assert "/api/ops" in body


def test_serves_index_when_dist_exists(server):
    serve.WEB_DIST.mkdir()
    (serve.WEB_DIST / "index.html").write_text("<html>floor app</html>")
    status, body = _get("/", server)
    assert status == 200
    assert "floor app" in body


def test_falls_back_to_index_for_unknown_paths(server):
    serve.WEB_DIST.mkdir()
    (serve.WEB_DIST / "index.html").write_text("<html>floor app</html>")
    status, body = _get("/some/spa/route", server)
    assert status == 200
    assert "floor app" in body
