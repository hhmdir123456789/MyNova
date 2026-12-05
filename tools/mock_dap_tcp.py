#!/usr/bin/env python3
"""最小 DAP over TCP 适配器（E2E 用）：只按协议返回可断言的响应。

用途：验证 MyNova 的 TCP transport（`MYNOVA_DAP_TCP=host:port`）。
    python tools/mock_dap_tcp.py 5682
"""
import json
import os
import socketserver
import sys

_seq = [0]


def next_seq():
    _seq[0] += 1
    return _seq[0]


class Handler(socketserver.StreamRequestHandler):
    def send(self, message):
        body = json.dumps(message, ensure_ascii=False).encode("utf-8")
        self.wfile.write(b"Content-Length: %d\r\n\r\n" % len(body))
        self.wfile.write(body)
        self.wfile.flush()

    def respond(self, request, body=None):
        payload = {
            "seq": next_seq(),
            "type": "response",
            "request_seq": request.get("seq", 0),
            "success": True,
            "command": request.get("command", ""),
        }
        if body is not None:
            payload["body"] = body
        self.send(payload)

    def event(self, name, body=None):
        payload = {"seq": next_seq(), "type": "event", "event": name}
        if body is not None:
            payload["body"] = body
        self.send(payload)

    def handle(self):
        breakpoints = [1]
        stop_line = 1
        while True:
            headers = {}
            while True:
                line = self.rfile.readline()
                if not line:
                    return
                line = line.strip()
                if not line:
                    break
                key, _, value = line.decode("ascii", "replace").partition(":")
                headers[key.strip().lower()] = value.strip()
            length = int(headers.get("content-length", "0"))
            if length <= 0:
                return
            request = json.loads(self.rfile.read(length).decode("utf-8"))
            command = request.get("command", "")
            arguments = request.get("arguments") or {}
            if command == "initialize":
                self.respond(request, {"supportsConfigurationDoneRequest": True})
                self.event("initialized")
            elif command in ("launch", "attach"):
                self.respond(request, {})
            elif command == "setBreakpoints":
                requested = arguments.get("breakpoints") or []
                breakpoints = [int(item.get("line", 1)) for item in requested]
                self.respond(
                    request,
                    {"breakpoints": [{"verified": True, "line": line} for line in breakpoints]},
                )
            elif command == "configurationDone":
                self.respond(request, {})
                stop_line = breakpoints[0] if breakpoints else 1
                self.event("output", {"category": "stdout", "output": "mock tcp dap 已连接\n"})
                self.event(
                    "stopped",
                    {"reason": "breakpoint", "threadId": 1, "allThreadsStopped": True},
                )
            elif command == "threads":
                self.respond(request, {"threads": [{"id": 1, "name": "MainThread"}]})
            elif command == "stackTrace":
                self.respond(
                    request,
                    {
                        "stackFrames": [
                            {
                                "id": 1,
                                "name": "tcp_frame",
                                "source": {"name": "tcp.py", "path": "tcp.py"},
                                "line": stop_line,
                                "column": 1,
                            }
                        ]
                    },
                )
            elif command == "scopes":
                self.respond(
                    request,
                    {"scopes": [{"name": "Local", "variablesReference": 1, "expensive": False}]},
                )
            elif command == "evaluate":
                self.respond(request, {"result": "42", "type": "int", "variablesReference": 0})
            elif command == "setExceptionBreakpoints":
                self.respond(request, {"breakpoints": []})
            elif command == "variables":
                self.respond(
                    request,
                    {"variables": [{"name": "value", "value": "42", "type": "int"}]},
                )
            elif command == "continue":
                self.respond(request, {"allThreadsContinued": True})
                self.event("continued", {"threadId": 1, "allThreadsContinued": True})
                self.event("terminated", {})
                return
            elif command == "disconnect":
                self.respond(request, {})
                return


def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 5682
    with socketserver.TCPServer(("127.0.0.1", port), Handler) as server:
        print(f"mock tcp dap listening on 127.0.0.1:{port}", flush=True)
        server.serve_forever()


if __name__ == "__main__":
    main()
