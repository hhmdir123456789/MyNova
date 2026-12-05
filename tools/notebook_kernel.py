#!/usr/bin/env python3
"""MyNova 的极简 Python 内核：按行 JSON 协议执行代码单元。

请求（stdin，一行一个 JSON）：
    {"protocol": 1, "code": "x = 21"}
响应（stdout）：
    {"protocol": 1, "stdout": "...", "result": "repr 或 null", "error": "traceback 或 null"}

单元共享同一个全局命名空间；最后一个表达式会用 repr 返回（类似 Jupyter 的 Out[n]）。
"""

import ast
import contextlib
import io
import json
import sys
import traceback

PROTOCOL = 1
_globals = {}


def execute(code):
    stdout = io.StringIO()
    result = None
    error = None
    try:
        tree = ast.parse(code, filename="<cell>", mode="exec")
        last_expression = None
        if tree.body and isinstance(tree.body[-1], ast.Expr):
            last_expression = ast.Expression(tree.body.pop().value)
        with contextlib.redirect_stdout(stdout):
            exec(compile(tree, "<cell>", "exec"), _globals)
            if last_expression is not None:
                value = eval(compile(last_expression, "<cell>", "eval"), _globals)
                if value is not None:
                    result = repr(value)
    except Exception:
        error = traceback.format_exc(limit=3)
    return {
        "protocol": PROTOCOL,
        "stdout": stdout.getvalue(),
        "result": result,
        "error": error,
    }


def main():
    for line in sys.stdin:
        line = line.strip()
        if not line:
            continue
        try:
            request = json.loads(line)
        except json.JSONDecodeError as error:
            print(
                json.dumps(
                    {
                        "protocol": PROTOCOL,
                        "stdout": "",
                        "result": None,
                        "error": f"内核收到非 JSON 请求: {error}",
                    },
                    ensure_ascii=False,
                ),
                flush=True,
            )
            continue
        if request.get("protocol") != PROTOCOL:
            print(
                json.dumps(
                    {
                        "protocol": PROTOCOL,
                        "stdout": "",
                        "result": None,
                        "error": f"协议版本不匹配: {request.get('protocol')!r}",
                    },
                    ensure_ascii=False,
                ),
                flush=True,
            )
            continue
        response = execute(request.get("code", ""))
        print(json.dumps(response, ensure_ascii=False), flush=True)


if __name__ == "__main__":
    main()
