"""Entry shim embedded in the app. Only independently pinned tools are run."""
import hashlib
import os
import sys

runtime, runner, program, expected = sys.argv[1:5]
sys.argv = sys.argv[4:]
sys.argv[0] = program
roots = tuple(os.path.normcase(os.path.realpath(p)) for p in (runtime, runner))
denied = ("socket.", "subprocess.", "os.spawn", "os.system", "os.exec",
          "os.startfile", "os.mkdir", "os.rename", "os.link", "os.symlink",
          "os.remove", "os.rmdir", "os.chmod", "os.truncate", "os.utime",
          "winreg.", "ctypes.dlopen", "shutil.")
writing = os.O_APPEND | os.O_CREAT | os.O_TRUNC | os.O_WRONLY | os.O_RDWR


def read_only(event, args):
    if event.startswith(denied) or (event == "open" and args[2] & writing):
        raise PermissionError("Only local diagnostic reads are allowed")
    if event in ("open", "os.scandir", "os.listdir"):
        item = args[0]
        if not isinstance(item, (str, bytes)):
            raise PermissionError("Unexpected handle")
        text = os.fsdecode(item)
        if text.startswith(("\\\\", "//")) and not text.startswith("\\\\?\\"):
            raise PermissionError("Network paths aren't diagnostic inputs")
        real = os.path.normcase(os.path.realpath(text))
        if not any(real == base or real.startswith(base + os.sep) for base in roots):
            raise PermissionError("Outside the selected runner")


sys.addaudithook(read_only)
with open(program, "rb") as f:
    source = f.read()
if hashlib.sha256(source).hexdigest() != expected:
    raise SystemExit(2)
__file__ = program
exec(compile(source, program, "exec"), globals())
