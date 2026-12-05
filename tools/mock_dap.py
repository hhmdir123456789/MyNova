#!/usr/bin/env python3
"""最小 DAP 适配器（E2E 用）：不真的调试 Python，只按协议返回可断言的响应。

用法（由 MyNova 启动）：
    MYNOVA_DAP="python tools\\mock_dap.py"
MyNova 会依次发 initialize → setBreakpoints → launch → configurationDone；
本脚本在 configurationDone 后发 stopped（停在该文件第一个断点行，默认第 1 行），
并支持 stackTrace / scopes / variables / continue / next / disconnect。
"""

import json
import os
import sys

_seq = [0]


def next_seq():
    _seq[0] += 1
    return _seq[0]


def read_message():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.strip()
        if not line:
            break
        key, _, value = line.decode("ascii", "replace").partition(":")
        headers[key.strip().lower()] = value.strip()
    length = int(headers.get("content-length", "0"))
    if length <= 0:
        return None
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))


def send(message):
    body = json.dumps(message, ensure_ascii=False).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(body))
    sys.stdout.buffer.write(body)
    sys.stdout.buffer.flush()


def respond(request, body=None, success=True, message=None):
    payload = {
        "seq": next_seq(),
        "type": "response",
        "request_seq": request.get("seq", 0),
        "success": success,
        "command": request.get("command", ""),
    }
    if body is not None:
        payload["body"] = body
    if message:
        payload["message"] = message
    send(payload)


def event(name, body=None):
    payload = {"seq": next_seq(), "type": "event", "event": name}
    if body is not None:
        payload["body"] = body
    send(payload)


def stopped(reason, line):
    event(
        "stopped",
        {
            "reason": reason,
            "threadId": 1,
            "allThreadsStopped": True,
        },
    )


def main():
    program = ""
    breakpoints = []
    stop_line = 1
    while True:
        request = read_message()
        if request is None:
            return
        command = request.get("command", "")
        arguments = request.get("arguments") or {}
        if command == "initialize":
            respond(request, {"supportsConfigurationDoneRequest": True})
            event("initialized")
        elif command in ("launch", "attach"):
            program = arguments.get("program") or ""
            respond(request, {})
        elif command == "setBreakpoints":
            requested = (arguments.get("breakpoints") or []) if isinstance(arguments, dict) else []
            breakpoints = [int(item.get("line", 1)) for item in requested if isinstance(item, dict)]
            respond(
                request,
                {"breakpoints": [{"verified": True, "line": line} for line in breakpoints]},
            )
        elif command == "configurationDone":
            respond(request, {})
            stop_line = breakpoints[0] if breakpoints else 1
            event("output", {"category": "stdout", "output": "mock 调试器已连接\n"})
            stopped("breakpoint", stop_line)
        elif command == "threads":
            respond(
                request,
                {
                    "threads": [
                        {"id": 1, "name": "MainThread"},
                        {"id": 2, "name": "Worker"},
                    ]
                },
            )
        elif command == "stackTrace":
            name = os.path.basename(program) if program else "mock.py"
            thread_id = arguments.get("threadId", 1)
            frame_name = "worker" if thread_id == 2 else "compute"
            respond(
                request,
                {
                    "stackFrames": [
                        {
                            "id": 1,
                            "name": frame_name,
                            "source": {"name": name, "path": program},
                            "line": stop_line,
                            "column": 1,
                        }
                    ]
                },
            )
        elif command == "scopes":
            respond(
                request,
                {
                    "scopes": [
                        {"name": "Local", "variablesReference": 1, "expensive": False}
                    ]
                },
            )
        elif command == "evaluate":
            respond(request, {"result": "42", "type": "int", "variablesReference": 0})
        elif command == "setExceptionBreakpoints":
            respond(request, {"breakpoints": []})
        elif command == "variables":
            respond(
                request,
                {
                    "variables": [
                        {"name": "value", "value": "42", "type": "int"}
                    ]
                },
            )
        elif command == "continue":
            respond(request, {"allThreadsContinued": True})
            event("continued", {"threadId": 1, "allThreadsContinued": True})
            event("terminated", {})
            return
        elif command in ("next", "stepIn", "stepOut", "pause"):
            respond(request, {})
            stopped("step", stop_line)
        elif command == "disconnect":
            respond(request, {})
            return
        else:
            respond(request, {})


if __name__ == "__main__":
    main()
