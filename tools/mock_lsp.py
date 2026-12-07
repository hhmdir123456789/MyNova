#!/usr/bin/env python3
"""MyNova 的 mock LSP 服务端（仅用于端到端验证客户端协议）。

不是真正的 Python 语言服务器：initialize 之后，didOpen 会发布两条
固定诊断，definition 固定跳回同一文件第 1 行第 1 列。

用法：
    MYNOVA_LSP="python tools/mock_lsp.py" cargo run -- file.py
"""

import json
import sys


def read_message():
    headers = {}
    while True:
        line = sys.stdin.buffer.readline()
        if not line:
            return None
        line = line.decode("utf-8").strip()
        if not line:
            break
        key, value = line.split(":", 1)
        headers[key.strip().lower()] = value.strip()
    length = int(headers.get("content-length", "0"))
    body = sys.stdin.buffer.read(length)
    return json.loads(body.decode("utf-8"))


def send(message):
    data = json.dumps(message, ensure_ascii=False).encode("utf-8")
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(data))
    sys.stdout.buffer.write(data)
    sys.stdout.buffer.flush()


def main():
    while True:
        message = read_message()
        if message is None:
            return
        method = message.get("method")
        request_id = message.get("id")

        if method == "initialize":
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "capabilities": {
                            "definitionProvider": True,
                            "codeActionProvider": True,
                            "hoverProvider": True,
                            "signatureHelpProvider": {},
                            "textDocumentSync": 1,
                        }
                    },
                }
            )
        elif method == "initialized":
            continue
        elif method == "textDocument/didOpen":
            uri = message["params"]["textDocument"]["uri"]
            diagnostics = [
                {
                    "range": {
                        "start": {"line": 2, "character": 0},
                        "end": {"line": 2, "character": 4},
                    },
                    "severity": 1,
                    "message": "mock: 第 3 行有一个错误",
                },
                {
                    "range": {
                        "start": {"line": 0, "character": 0},
                        "end": {"line": 0, "character": 2},
                    },
                    "severity": 2,
                    "message": "mock: 一条警告",
                },
            ]
            send(
                {
                    "jsonrpc": "2.0",
                    "method": "textDocument/publishDiagnostics",
                    "params": {"uri": uri, "diagnostics": diagnostics},
                }
            )
        elif method == "textDocument/completion":
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "isIncomplete": False,
                        "items": [
                            {"label": "mock_func", "insertText": "mock_func()"},
                            {"label": "mock_value", "insertText": "mock_value"},
                            {"label": "print", "insertText": "print()"},
                        ],
                    },
                }
            )
        elif method == "textDocument/hover":
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "contents": {
                            "kind": "markdown",
                            "value": "mock hover: `compute() -> int`",
                        }
                    },
                }
            )
        elif method == "textDocument/signatureHelp":
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "signatures": [
                            {
                                "label": "compute() -> int",
                                "parameters": [],
                            }
                        ],
                        "activeSignature": 0,
                        "activeParameter": 0,
                    },
                }
            )
        elif method == "textDocument/rename":
            uri = message["params"]["textDocument"]["uri"]
            parent = uri.rsplit("/", 1)[0]
            second = parent + "/rename_second.py"
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "changes": {
                            uri: [
                                {
                                    "range": {
                                        "start": {"line": 0, "character": 4},
                                        "end": {"line": 0, "character": 11},
                                    },
                                    "newText": "calc",
                                }
                            ],
                            second: [
                                {
                                    "range": {
                                        "start": {"line": 0, "character": 6},
                                        "end": {"line": 0, "character": 13},
                                    },
                                    "newText": "calc",
                                }
                            ],
                        }
                    },
                }
            )
        elif method == "textDocument/codeAction":
            uri = message["params"]["textDocument"]["uri"]
            only = message["params"].get("context", {}).get("only") or []
            if "source.organizeImports" in only:
                send(
                    {
                        "jsonrpc": "2.0",
                        "id": request_id,
                        "result": [
                            {
                                "title": "mock: 自动导入 os",
                                "kind": "quickfix",
                                "edit": {
                                    "changes": {
                                        uri: [
                                            {
                                                "range": {
                                                    "start": {"line": 0, "character": 0},
                                                    "end": {"line": 0, "character": 0},
                                                },
                                                "newText": "import os\n",
                                            }
                                        ]
                                    }
                                },
                            }
                        ],
                    }
                )
                return
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": [
                        {
                            "title": "mock: 把第 3 行前 4 个字符替换为 GOOD",
                            "kind": "quickfix",
                            "edit": {
                                "changes": {
                                    uri: [
                                        {
                                            "range": {
                                                "start": {"line": 2, "character": 0},
                                                "end": {"line": 2, "character": 4},
                                            },
                                            "newText": "GOOD",
                                        }
                                    ]
                                }
                            },
                        }
                    ],
                }
            )
        elif method == "textDocument/definition":
            uri = message["params"]["textDocument"]["uri"]
            send(
                {
                    "jsonrpc": "2.0",
                    "id": request_id,
                    "result": {
                        "uri": uri,
                        "range": {
                            "start": {"line": 0, "character": 0},
                            "end": {"line": 0, "character": 3},
                        },
                    },
                }
            )
        elif method == "shutdown":
            send({"jsonrpc": "2.0", "id": request_id, "result": None})
        elif method == "exit":
            return
        elif request_id is not None:
            send({"jsonrpc": "2.0", "id": request_id, "result": None})


if __name__ == "__main__":
    main()
