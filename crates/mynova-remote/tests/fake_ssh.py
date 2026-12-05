#!/usr/bin/env python3
"""假 ssh：把收到的参数原样打印出来，供 `mynova-remote` 单测验证参数拼装。

真实运行时用系统 ssh；这里只检查 "命令作为最后一个参数" 与目标/端口/私钥参数。
"""

import json
import sys


def main():
    print("fake-ssh " + json.dumps(sys.argv[1:], ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
