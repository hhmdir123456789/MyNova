#!/usr/bin/env python3
"""Mock OpenAI-compatible LLM for MyNova E2E (no external network)."""
import json
import sys
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HTML = """```html
<!DOCTYPE html>
<html lang="zh-CN">
<head><meta charset="utf-8"><title>Mock App</title></head>
<body>
<h1 id="title">Mock App</h1>
<button id="btn" onclick="document.getElementById('out').textContent='clicked'">Click</button>
<p id="out">ready</p>
<script>localStorage.setItem('mock_app','1');</script>
</body>
</html>
```"""


class Handler(BaseHTTPRequestHandler):
    def do_POST(self):
        length = int(self.headers.get("Content-Length", "0"))
        self.rfile.read(length)
        payload = {
            "choices": [
                {"message": {"role": "assistant", "content": HTML}}
            ]
        }
        body = json.dumps(payload).encode("utf-8")
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, *args):
        return


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 18765
    ThreadingHTTPServer(("127.0.0.1", port), Handler).serve_forever()


if __name__ == "__main__":
    main()
