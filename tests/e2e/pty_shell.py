#!/usr/bin/env python3
"""Type lines into an interactive shell on a pseudo-terminal and print the output.

Usage: pty_shell.py "line 1\nline 2" shell [args...]
"""
import os
import pty
import select
import sys
import time


def read_for(fd, seconds):
    end = time.time() + seconds
    while time.time() < end:
        if select.select([fd], [], [], 0.1)[0]:
            try:
                data = os.read(fd, 4096)
            except OSError:
                return
            sys.stdout.buffer.write(data)


lines, command = sys.argv[1], sys.argv[2:]
pid, fd = pty.fork()
if pid == 0:
    os.environ["TERM"] = "xterm"
    os.execvp(command[0], command)
read_for(fd, 2)
for line in lines.split("\n") + ["exit"]:
    os.write(fd, (line + "\r").encode())
    read_for(fd, 1)
