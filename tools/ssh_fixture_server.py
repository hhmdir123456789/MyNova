#!/usr/bin/env python3
"""E2E 用的本地 SSH 服务端（asyncssh）：任何公钥都接受，执行命令统一回标记。

启动：python tools/ssh_fixture_server.py [port]
客户端：ssh -i <key> -p <port> mynova@127.0.0.1 "echo ..."
"""

import asyncio
import sys

import asyncssh


class FixtureServer(asyncssh.SSHServer):
    def begin_auth(self, username):
        return True

    def password_auth_supported(self):
        return False

    def public_key_auth_supported(self):
        return True

    def validate_public_key(self, username, key):
        return True


async def process_factory(process):
    if "remote_demo.py" in process.command:
        process.stdout.write("print('remote')\n")
        process.exit(0)
    process.stdout.write(f"mynova-ssh-ok {process.command}\n")
    process.exit(0)


async def main():
    port = int(sys.argv[1]) if len(sys.argv) > 1 else 2222
    host_key = asyncssh.generate_private_key("ssh-ed25519")
    await asyncssh.create_server(
        FixtureServer,
        "127.0.0.1",
        port,
        server_host_keys=[host_key],
        process_factory=process_factory,
    )
    print("ready", flush=True)
    await asyncio.Future()


if __name__ == "__main__":
    try:
        asyncio.run(main())
    except KeyboardInterrupt:
        pass
