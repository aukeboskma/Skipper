"""The terminals of the management page: a shell on a VM, over the SSH key of this machine, so
nobody needs a key on their own computer. Used by the worker of skipper_manage.py, which has
checked by then who asks.

A terminal belongs to the login that opened it. It ends when that login ends, when no page
reads it any more, and when nobody typed for half an hour.
"""

import base64
import binascii
import fcntl
import os
import pty
import secrets
import signal
import struct
import subprocess
import termios
import threading
import time

MOST = 16
KEEP = 1_000_000  # bytes that a page can still get when it was away for a moment
PART = 256_000  # at most this much of one terminal at once, so that the others get a turn
WAIT = 20  # a page asks again after this long without news
GONE = 60  # nobody reads it any more
IDLE = 30 * 60


class Full(Exception):
    pass


class Terminal:
    def __init__(self, cmd, owner, size, ended, news):
        self.owner, self.ended = owner, ended
        self.news, self.writing = news, threading.Lock()  # `news` is one for all terminals
        self.data, self.start, self.closed = bytearray(), 0, False
        self.typed = self.read_at = time.monotonic()
        self.master, slave = pty.openpty()
        try:
            self.resize(*size)
            env = {"PATH": "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin", "TERM": "xterm-256color", "LANG": "C.UTF-8", "HOME": "/root"}
            # setsid makes it the terminal of the shell: Ctrl+C and programs like top need that.
            self.process = subprocess.Popen(["setsid", "--ctty", *cmd], stdin=slave, stdout=slave, stderr=slave, env=env, cwd="/", close_fds=True)
        except BaseException:
            os.close(self.master)
            raise
        finally:
            os.close(slave)
        threading.Thread(target=self.collect, daemon=True).start()

    def collect(self):
        while True:
            try:
                got = os.read(self.master, 65536)
            except OSError:  # how Linux says that the other side is gone
                got = b""
            with self.news:
                self.data += got
                if (extra := len(self.data) - KEEP) > 0:
                    del self.data[:extra]
                    self.start += extra
                if not got:
                    self.closed = True
                self.news.notify_all()
            if not got:
                break
        self.kill()
        self.process.wait()
        with self.writing, self.news:
            os.close(self.master)
            self.master = None
        self.ended()

    def has(self, start):
        return self.closed or self.start + len(self.data) > start

    def read(self, start):
        """What came after byte `start`. Only with `news` held."""
        self.read_at = time.monotonic()
        end = self.start + len(self.data)
        at = min(max(start, self.start), end)
        got = bytes(self.data[at - self.start :][:PART])
        return {"data": base64.b64encode(got).decode(), "next": at + len(got), "closed": self.closed and at + len(got) == end}

    def write(self, data):
        self.typed = time.monotonic()
        # Not the other lock: this waits when a program does not read its keys.
        with self.writing:
            while data and self.master is not None:
                try:
                    data = data[os.write(self.master, data) :]
                except OSError:
                    return

    def resize(self, cols, rows):
        with self.news:
            if self.master is not None:
                fcntl.ioctl(self.master, termios.TIOCSWINSZ, struct.pack("HHHH", rows, cols, 0, 0))

    def kill(self):
        try:
            os.killpg(self.process.pid, signal.SIGHUP)
        except ProcessLookupError:
            # Just started, so it has no group of its own yet; or it is gone, then this does nothing.
            self.process.send_signal(signal.SIGHUP)
        except PermissionError:
            pass


class Terminals:
    def __init__(self):
        self.lock = threading.Lock()
        self.all = {}
        self.news = threading.Condition()

    def open(self, cmd, owner, size, ended=lambda: None):
        with self.lock:
            self.tidy()
            if len(self.all) >= MOST:
                raise Full
            key = secrets.token_hex(16)
            self.all[key] = Terminal(cmd, owner, size, ended, self.news)
            return key

    def tidy(self, active=lambda owner: True):
        t = time.monotonic()
        for key, x in list(self.all.items()):
            if t - x.read_at > GONE + (WAIT if not x.closed else 0) or t - x.typed > IDLE or not active(x.owner):
                x.kill()
                del self.all[key]

    def keep_tidy(self, active):
        """`active(owner)`: whether that login still counts."""
        while True:
            time.sleep(10)
            with self.lock:
                self.tidy(active)

    def get(self, key, owner):
        """None for one that is not there, and for one of somebody else."""
        x = self.all.get(key) if isinstance(key, str) else None
        return x if x and secrets.compare_digest(x.owner, owner) else None

    def read(self, at, owner, wait=WAIT):
        """News of several terminals ({id: first byte}) in one answer, because a browser keeps only
        a few requests open at once. Waits until there is some; None for one that is gone."""
        found = {key: self.get(key, owner) for key in at}
        there = {key: x for key, x in found.items() if x}
        for x in there.values():
            x.read_at = time.monotonic()
        with self.news:
            if there and len(there) == len(at):
                self.news.wait_for(lambda: any(x.has(at[key]) for key, x in there.items()), wait)
            return {key: x and x.read(at[key]) for key, x in found.items()}

    def end(self, owner):
        with self.lock:
            self.tidy(lambda o: o != owner)


def size_of(body):
    """(columns, rows) that a page asks for."""
    try:
        return max(2, min(500, int(body.get("cols", 80)))), max(2, min(300, int(body.get("rows", 24))))
    except (TypeError, ValueError):
        return 80, 24


def keys_of(body):
    try:
        return base64.b64decode(body.get("data", ""), validate=True)
    except (TypeError, ValueError, binascii.Error):
        return b""
