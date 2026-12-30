"""Temporary loopback-only fixtures for src/loopback.rs. Never execute client commands."""
import asyncio, sys, threading
from pathlib import Path
import asyncssh
from pyftpdlib.authorizers import DummyAuthorizer
from pyftpdlib.handlers import FTPHandler
from pyftpdlib.servers import FTPServer

root = Path(sys.argv[1])
identity = asyncssh.generate_private_key("ssh-ed25519")
identity.write_private_key(root / "identity", passphrase="local-test")
auth = DummyAuthorizer()
auth.add_user("test", "fixture", str(root), perm="elrw")
FTPHandler.authorizer = auth
ftp = FTPServer(("127.0.0.1", 0), FTPHandler)
stop_ftp = threading.Event()

def serve_ftp():
    while not stop_ftp.is_set():
        ftp.ioloop.loop(timeout=0.1, blocking=False)

worker = threading.Thread(target=serve_ftp, daemon=True)
worker.start()

class TestServer(asyncssh.SSHServer):
    def begin_auth(self, username):
        return True
    def password_auth_supported(self):
        return True
    def public_key_auth_supported(self):
        return True
    def validate_password(self, username, password):
        return username == "test" and password == "fixture"
    def validate_public_key(self, username, key):
        return username == "test" and key == identity.convert_to_public()

async def session(process):
    if process.command:
        if "PORTLIGHT_BEGIN" in process.command:
            process.stdout.write("PORTLIGHT_BEGIN\ncpu 1 2 3 4 5 6 7 8\ncpu0 1 1 1 2 3 3 3 4\ncpu1 0 1 2 2 2 3 4 4\n100 20\n900 180\n0 0\n42.0\n1 2 3\nLinux test 6\n")
        elif "PORTLIGHT_MOUNTS" in process.command:
            process.stdout.write("PORTLIGHT_MOUNTS\nFilesystem Type 1024-blocks Used Available Capacity Mounted on\n/dev/sda1 ext4 1000 500 500 50% /\n")
        elif "PORTLIGHT_DOCKER" in process.command:
            process.stdout.write("PORTLIGHT_DOCKER\nabc|api|nginx|running|Up 2 hours|80/tcp\n")
        elif "PORTLIGHT_PROCESSES" in process.command:
            process.stdout.write("PORTLIGHT_PROCESSES\n77 test S 1.3 0.5 540 00:10 worker\n")
            for start in range(1000, 17000, 500):
                process.stdout.write("".join(f"{pid} test S 0.1 0.5 540 00:10 worker-{pid}\n" for pid in range(start, start + 500)))
                await process.stdout.drain()
        elif process.command == "uname -sr":
            process.stdout.write("Linux 6.8-test\n")
        process.exit(0)
    else:
        async for line in process.stdin:
            process.stdout.write("echoed." + line)

async def main():
    server = await asyncssh.create_server(
        TestServer, "127.0.0.1", 0,
        server_host_keys=[asyncssh.generate_private_key("ssh-ed25519")],
        process_factory=session,
        sftp_factory=lambda channel: asyncssh.SFTPServer(channel, chroot=str(root)))
    print(server.get_port(), ftp.socket.getsockname()[1], flush=True)
    await asyncio.to_thread(sys.stdin.buffer.read, 1)
    server.close()
    await server.wait_closed()
    stop_ftp.set()
    worker.join()
    ftp.close_all()

asyncio.run(main())
