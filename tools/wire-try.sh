#!/usr/bin/env bash
# Sends a key and a long chat with this system's curl to an https server on this computer, the way the assistant
# does with a server of the user's own, and looks whether everything arrives unchanged.
set -euo pipefail
cd "$(dirname "$0")/.."
place="$(mktemp -d)"
python="$(command -v python3 || command -v python)"
(cd "$place" && MSYS_NO_PATHCONV=1 openssl req -x509 -newkey rsa:2048 -nodes -days 1 -subj /CN=localhost -keyout key.pem -out cert.pem 2>/dev/null)
cat > "$place/server.py" <<'END'
import http.server, os, ssl

class Echo(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        body = self.rfile.read(int(self.headers["content-length"]))
        said = f"{self.headers['x-api-key']}|{self.headers['content-type']}|".encode() + body
        self.send_response({"/echo": 200, "/moved": 302}.get(self.path, 403))
        self.send_header("location", "/echo")
        self.send_header("content-length", str(len(said)))
        self.end_headers()
        self.wfile.write(said)

    def log_message(self, *_):
        pass

server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Echo)
safe = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
safe.load_cert_chain("cert.pem", "key.pem")
server.socket = safe.wrap_socket(server.socket, server_side=True)
with open("port.new", "w") as f:
    f.write(str(server.server_port))
os.replace("port.new", "port")
# A client that does not trust it is part of the test.
server.handle_error = lambda *_: None
server.serve_forever()
END
(cd "$place" && exec "$python" -I server.py) &
server=$!
# Windows removes the folder only when the server is really gone.
trap 'kill "$server" 2>/dev/null || true; for _ in 1 2 3 4 5 6; do rm -rf "$place" 2>/dev/null && break; sleep 0.5; done' EXIT
# A busy machine takes its time to start Python.
for _ in $(seq 600); do [ -f "$place/port" ] && break; kill -0 "$server" 2>/dev/null || break; sleep 0.1; done
[ -f "$place/port" ] || { echo "The test server did not start." >&2; exit 1; }
WIRE="https://127.0.0.1:$(cat "$place/port")" cargo test --locked -p telelink-desktop "$@" a_server_gets_what_was_said -- --ignored
