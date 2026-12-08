#!/usr/bin/env python3
# SPDX-License-Identifier: GPL-2.0-or-later
"""Run real console/PAM checks in a disposable, networkless Linux QEMU guest.

Requires a VT-enabled x86_64 kernel, static BusyBox, QEMU, OpenSSL, and the
release binary linked against the host PAM libraries. Never installs the
locker, configures host PAM, or accesses host TTYs.
"""
import argparse
import gzip
import io
import json
from pathlib import Path
import re
import select
import secrets
import stat
import string
import subprocess
import tempfile
import time

INIT = r"""#!/bin/busybox sh
set -eu
export PATH=/bin:/sbin
/bin/busybox --install -s /bin
mount -t devtmpfs devtmpfs /dev
mount -t proc proc /proc
mount -t sysfs sysfs /sys
mount -t tmpfs tmpfs /run
syslogd -O /run/test-syslog
screen() { dd if=/dev/vcsa bs=4 skip=1 2>/dev/null | hexdump -v -e '1/1 "%c" 1/1 ""'; }
fail() { echo "VM FAIL: $*"; screen | fold -w 80; echo; cat /run/test-syslog; poweroff -f; exit 1; }
active() { cat /sys/class/tty/tty0/active; }
blocked() {
    local old
    old=$(active)
    timeout -s KILL 1 chvt "$1" 2>/dev/null || true
    [ "$(active)" = "$old" ]
}
chvt 1 || fail "initial VT"
exec 9>/dev/tty1
# No getty in this guest. Mark tty1 owned by a throwaway non-root user so
# session detection selects the user, rather than root, for authentication.
chown 1000 /dev/tty1
/bin/physlock-rs -l || fail "switch-only lock"
blocked 3 || fail "switch-only latch did not block"
echo "VM SWITCH-ONLY BLOCKED"
/bin/physlock-rs -L || fail "switch-only unlock"
chvt 3 || fail "switch was not restored by -L"
[ "$(active)" = tty3 ] || fail "wrong target after -L"
chvt 1 || fail "return to tty1"
echo "VM SWITCH-ONLY RESTORED"
old_sysrq=$(cat /proc/sys/kernel/sysrq)
old_printk=$(cat /proc/sys/kernel/printk)
echo 1 >/proc/sys/kernel/sysrq
echo '7 4 1 7' >/proc/sys/kernel/printk
expect_printk=$(cat /proc/sys/kernel/printk)
/bin/physlock-rs -dms -p "Physlock test" || fail "detached readiness"
locked_vt=$(active)
[ "$locked_vt" != tty1 ] || fail "detached readiness preceded VT switch"
[ "$(cat /proc/sys/kernel/sysrq)" = 0 ] || fail "SysRq was not disabled"
level=$(awk '{print $1}' /proc/sys/kernel/printk)
[ "$level" = 1 ] || fail "console printk was not lowered"
blocked 1 || fail "could switch back to original VT before auth"
if /bin/physlock-rs -L >/dev/null 2>&1; then
    fail "a second instance released the running locker"
fi
echo "VM READY FOR WRONG PASSWORD"
sleep 5
[ "$(active)" = "$locked_vt" ] || fail "wrong password accepted"
blocked 1 || fail "wrong password lifted switch lock"
screen | grep -q "Authentication failed" || fail "wrong password was not processed by PAM"
echo "VM WRONG REJECTED"
i=0
while [ "$(active)" != tty1 ]; do
    i=$((i + 1))
    [ "$i" -lt 100 ] || fail "correct password did not return to VT1"
    sleep .1
done
[ "$(cat /proc/sys/kernel/sysrq)" = 1 ] || fail "SysRq was not restored"
[ "$(cat /proc/sys/kernel/printk)" = "$expect_printk" ] || fail "printk was not restored"
chvt 3 || fail "switching did not resume after successful authentication"
[ "$(active)" = tty3 ] || fail "wrong target after authenticated unlock"
echo "$old_sysrq" >/proc/sys/kernel/sysrq
echo "$old_printk" >/proc/sys/kernel/printk
echo "VM AUTHENTICATED: valid PAM authentication restored original VT, switching and sysctls"
chvt 1 || fail "return to tty1 before account policy test"
printf '%s\n' 'auth required pam_unix.so' 'account required pam_deny.so' > /etc/pam.d/physlock
/bin/physlock-rs -d -p "Account policy test" || fail "start account policy test"
account_vt=$(active)
echo "VM READY FOR DENIED ACCOUNT"
sleep 5
[ "$(active)" = "$account_vt" ] || fail "PAM account denial did not prevent unlock"
blocked 1 || fail "PAM account denial lifted switch block"
screen | grep -q "Authentication failed" || fail "account-denial attempt not processed"
echo "VM PASS: switch-only control, wrong password, valid PAM unlock, settings restored, account denial preserved lock"
poweroff -f
"""

def capture(args):
    return subprocess.check_output(args, text=True)

def initrd(binary, busybox, path, password):
    pam_dir = Path("/usr/lib/x86_64-linux-gnu/security")
    imports = (binary, pam_dir / "pam_unix.so", pam_dir / "pam_deny.so",
               Path("/usr/sbin/unix_chkpwd"), Path("/sbin/unix_chkpwd"))
    files = {"/bin/busybox": (busybox.read_bytes(), 0o755),
             "/bin/physlock-rs": (binary.read_bytes(), 0o755),
             "/init": (INIT.encode(), 0o755)}
    for imported in imports:
        if imported != binary:
            files[str(imported)] = (imported.read_bytes(), 0o755)
        for lib in re.findall(r"(?:=>\s+|^\s*)(/\S+) \(", capture(["ldd", imported]), re.M):
            files[lib] = (Path(lib).read_bytes(), 0o755)
    test_hash = subprocess.check_output(
        ["openssl", "passwd", "-6", "-salt", "physlocktest", "-stdin"],
        input=password, text=True,
    ).strip()
    for location, data, mode in [
        ("/etc/passwd", "root:x:0:0:root:/root:/bin/sh\nguest:x:1000:1000:Guest:/home/guest:/bin/sh\n", 0o644),
        ("/etc/group", "root:x:0:\nguest:x:1000:\n", 0o644),
        ("/etc/shadow", f"root:!:19000:0:99999:7:::\nguest:{test_hash}:19000:0:99999:7:::\n", 0o600),
        ("/etc/nsswitch.conf", "passwd: files\nshadow: files\ngroup: files\n", 0o644),
        ("/etc/pam.d/physlock", "# Guest only, not for installation\nauth required pam_unix.so debug\naccount required pam_unix.so debug\n", 0o644),
    ]:
        files[location] = (data.encode(), mode)
    folders = {Path(p) for p in ("/dev", "/sys", "/proc", "/run", "/root", "/home/guest")}
    for name in [*files.keys(), *map(str, folders)]:
        folders.update(Path(name).parents)
    out = io.BytesIO()
    seq = 0
    def add(name, mode, data, major=0, minor=0):
        nonlocal seq
        seq += 1
        name = name.lstrip("/").encode() + b"\0"
        fields = [seq, mode, 0, 0, 1, 0, len(data), 0, 0, major, minor, len(name), 0]
        out.write(b"070701" + "".join(f"{i:08x}" for i in fields).encode() + name)
        out.write(b"\0" * ((-out.tell()) % 4))
        out.write(data)
        out.write(b"\0" * ((-out.tell()) % 4))
    for directory in sorted(folders, key=lambda p: (len(p.parts), str(p))):
        if str(directory) != "/":
            add(str(directory), stat.S_IFDIR | 0o755, b"")
    add("/dev/console", stat.S_IFCHR | 0o600, b"", 5, 1)
    for name, (payload, mode) in sorted(files.items()):
        add(name, stat.S_IFREG | mode, payload)
    add("TRAILER!!!", 0, b"")
    path.write_bytes(gzip.compress(out.getvalue(), mtime=0))

def wait_for(predicate, seconds=100):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        if predicate():
            return
        time.sleep(0.1)
    raise RuntimeError("guest did not reach the expected checkpoint")

def run(args, binary):
    password = "".join(secrets.choice(string.ascii_lowercase) for _ in range(16))
    with tempfile.TemporaryDirectory(prefix="physlock-qemu-") as d:
        wd = Path(d)
        serial = wd / "serial"
        stderr = wd / "qemu.stderr"
        initrd(binary, args.busybox, wd / "initrd.gz", password)
        cmd = [args.qemu, "-machine", "pc,accel=tcg", "-m", "384", "-smp", "1",
               "-nodefaults", "-no-reboot", "-display", "none", "-vga", "std",
               "-nic", "none", "-qmp", "stdio",
               "-serial", f"file:{serial}", "-kernel", str(args.kernel),
               "-initrd", str(wd / "initrd.gz"),
               "-append", "console=tty0 console=ttyS0 rdinit=/init quiet"]
        if args.bios_dir:
            cmd += ["-L", args.bios_dir]
        with open(stderr, "wb") as error_log, subprocess.Popen(
            cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=error_log, bufsize=0
        ) as vm:
            def read_serial():
                return serial.read_text(errors="replace") if serial.exists() else ""
            def checkpoint(mark):
                def ready():
                    content = read_serial()
                    if "VM FAIL:" in content or "Kernel panic" in content or vm.poll() is not None and mark not in content:
                        raise RuntimeError("guest failed before " + mark)
                    return mark in content
                wait_for(ready)
            try:
                checkpoint("VM READY FOR WRONG PASSWORD")
                def read_qmp():
                    if not select.select([vm.stdout], [], [], 8)[0]:
                        raise RuntimeError("no response from QEMU monitor")
                    return json.loads(vm.stdout.readline())

                def invoke(name, arguments=None):
                    vm.stdin.write((json.dumps({"execute": name, "arguments": arguments or {}}) + "\n").encode())
                    vm.stdin.flush()
                    while True:
                        reply = read_qmp()
                        if "error" in reply:
                            raise RuntimeError(reply["error"])
                        if "return" in reply:
                            return reply["return"]

                def keys(word):
                    for key in [*word, "ret"]:
                        invoke("send-key", {"keys": [{"type": "qcode", "data": key}], "hold-time": 40})
                        time.sleep(0.1)

                read_qmp()
                invoke("qmp_capabilities")
                keys("wrong")
                checkpoint("VM WRONG REJECTED")
                keys(password)
                checkpoint("VM READY FOR DENIED ACCOUNT")
                keys(password)
                checkpoint("VM PASS:")
                vm.wait(timeout=10)
                if vm.returncode != 0:
                    raise RuntimeError(f"QEMU exit status {vm.returncode}")
            finally:
                if vm.poll() is None:
                    vm.kill()
                print(read_serial())
                if stderr.stat().st_size:
                    print(stderr.read_text())

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--qemu", default="qemu-system-x86_64")
    parser.add_argument("--kernel", required=True, type=Path)
    parser.add_argument("--busybox", required=True, type=Path)
    parser.add_argument("--bios-dir")
    parser.add_argument("--binary", default=Path("target/release/physlock-rs"), type=Path)
    args = parser.parse_args()
    run(args, args.binary.resolve(strict=True))

if __name__ == "__main__":
    main()
