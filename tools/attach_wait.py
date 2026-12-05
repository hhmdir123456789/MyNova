#!/usr/bin/env python3
"""等 MyNova 的 debugpy adapter 开始在指定端口监听，再启动被调试目标连过去。

用法（由 cases.ps1 的 Prepare 启动）：
    python tools/attach_wait.py 5679 tools/e2e/fixtures/attach_demo.py <pidfile>

思路：对 127.0.0.1:port 做 bind 探测——adapter 已监听时 bind 会 EADDRINUSE；
未监听时 bind 成功（立刻关闭），不会像 connect 探测那样占用 adapter 的单客户端连接。
"""
import os
import socket
import subprocess
import sys
import time


def is_listening(port: int) -> bool:
    probe = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    probe.settimeout(0.2)
    try:
        probe.bind(("127.0.0.1", port))
        return False
    except OSError:
        return True
    finally:
        probe.close()


def main() -> int:
    port = int(sys.argv[1])
    script = os.path.abspath(sys.argv[2])
    pidfile = sys.argv[3]
    deadline = time.time() + 45
    while time.time() < deadline:
        if is_listening(port):
            break
        time.sleep(0.25)
    else:
        return 2

    child = subprocess.Popen(
        [sys.executable, "-m", "debugpy", "--connect", f"127.0.0.1:{port}", script],
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
        creationflags=getattr(subprocess, "DETACHED_PROCESS", 0),
    )
    with open(pidfile, "w", encoding="utf-8") as handle:
        handle.write(str(child.pid))
    child.wait()
    return 0


if __name__ == "__main__":
    sys.exit(main())
