#!/usr/bin/env python3
"""Checks an `strace -f` log of discover_probe (Discovery Spec §19.2; E14-08).

Fails on any program started beyond the probe itself, any network socket or connection, or any
file opened or changed for writing. Usage: check-strace.py <log>...
"""
import re
import sys

WRITE_FLAGS = re.compile(r"O_(WRONLY|RDWR|CREAT|TRUNC|APPEND)")
CHANGES = re.compile(r"^\d+\s+(creat|mkdir|mkdirat|rename|renameat2?|unlink|unlinkat|link|linkat|symlink|symlinkat)\(")


def check(path):
    problems = []
    execs = 0
    with open(path, encoding="utf-8", errors="replace") as f:
        for line in f:
            line = line.rstrip("\n")
            call = re.match(r"^\d+\s+(\w+)\(", line)
            if not call:
                continue
            name = call.group(1)
            if name in ("execve", "execveat"):
                execs += 1
                if execs > 1:
                    problems.append(f"started a program: {line}")
            elif name in ("socket", "connect", "socketpair", "sendto", "bind"):
                problems.append(f"network: {line}")
            elif name in ("open", "openat", "openat2") and WRITE_FLAGS.search(line):
                problems.append(f"opened for writing: {line}")
            elif CHANGES.match(line):
                problems.append(f"changed the file system: {line}")
    return problems


def main():
    failed = False
    for path in sys.argv[1:]:
        problems = check(path)
        print(f"{'FAIL' if problems else 'ok  '} {path}")
        for p in problems[:20]:
            print(f"       {p}")
        failed |= bool(problems)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
