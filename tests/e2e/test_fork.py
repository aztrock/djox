"""A process that used djox's async code and then forks: gunicorn's `--preload`, Celery's workers.

A forked process gets a copy of its parent's memory, but not of its threads.
djox's databases and pooled threads live on threads, so the child needs its own.

Each test runs a small program of its own: forking pytest's process, with
everything it has open, would not say much.
"""

import os
import signal
import subprocess
import sys
from pathlib import Path

import pytest

ON_POSTGRES = os.environ.get("DJOX_TEST_DATABASE") == "postgres"

pytestmark = pytest.mark.skipif(not hasattr(os, "fork"), reason="this system can't fork")

# The start of every program: Django's settings, and `in_a_child()`.
START = """
import asyncio, os, sys
from urllib.parse import urlsplit
import django
from django.conf import settings

server = urlsplit(os.environ.get("DJOX_POSTGRES_URL", ""))
if os.environ.get("DJOX_TEST_DATABASE") == "postgres":
    database = {
        "ENGINE": "djox.backends.postgresql", "NAME": server.path.strip("/") or "postgres", "HOST": server.hostname,
        "PORT": server.port or 5432, "USER": server.username, "PASSWORD": server.password,
    }
else:
    database = {"ENGINE": "djox.backends.sqlite3", "NAME": sys.argv[1]}
settings.configure(DATABASES={"default": database}, INSTALLED_APPS=["djox"])
django.setup()

import djox
from djox import _threads

async def read():
    return await djox.connections["default"].fetch_all("SELECT 1")

async def on_a_pooled_thread():
    return await _threads.run_django_method("default", lambda: "done", writes=False)

def in_a_child(function):
    # `exit()` and not `os._exit()`: a worker that ends also frees what it holds.
    sys.stdout.flush()
    child = os.fork()
    if child == 0:
        function()
        sys.exit()
    _, status = os.waitpid(child, 0)
    assert status == 0, status
"""


def output_of(program: str, tmp_path: Path) -> list[str]:
    """The lines `program` prints. It fails, rather than hang, when something waits forever."""
    # `start_new_session`: the program and its children form a group, so a child that hangs can be stopped too.
    with subprocess.Popen(
        [sys.executable, "-c", START + program, str(tmp_path / "app.sqlite3")],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
        start_new_session=True,
    ) as running:
        try:
            output, errors = running.communicate(timeout=20)
        except subprocess.TimeoutExpired:
            os.killpg(running.pid, signal.SIGKILL)
            raise
    assert running.returncode == 0, errors
    return output.splitlines()


@pytest.mark.skipif(not ON_POSTGRES, reason="SQLite forbids it")
def test_async_queries_work_in_the_child_and_still_in_the_parent(tmp_path: Path) -> None:
    program = """
asyncio.run(read())
for number in range(3):
    in_a_child(lambda: print("child", asyncio.run(read())))
    print("parent", asyncio.run(read()))
"""
    assert output_of(program, tmp_path) == ["child [(1,)]", "parent [(1,)]"] * 3


def test_the_child_has_pooled_threads_of_its_own(tmp_path: Path) -> None:
    program = """
asyncio.run(on_a_pooled_thread())
in_a_child(lambda: print("child", asyncio.run(on_a_pooled_thread())))
print("parent", asyncio.run(on_a_pooled_thread()))
"""
    assert output_of(program, tmp_path) == ["child done", "parent done"]


@pytest.mark.sqlite_only("a Postgres server doesn't mind")
def test_a_sqlite_file_open_before_the_fork_is_a_clear_error(tmp_path: Path) -> None:
    program = """
def read_in_vain():
    try:
        asyncio.run(read())
    except RuntimeError as error:
        print("child", error)

asyncio.run(read())
in_a_child(read_in_vain)
print("parent", asyncio.run(read()))
"""
    child, parent = output_of(program, tmp_path)

    assert "before this process was forked" in child
    assert parent == "parent [(1,)]"


@pytest.mark.skipif(not ON_POSTGRES, reason="closing SQLite doesn't wait for its threads")
def test_a_database_closed_before_the_fork_opens_again_in_both(tmp_path: Path) -> None:
    program = """
asyncio.run(read())
djox.connections.close_all()
in_a_child(lambda: print("child", asyncio.run(read())))
print("parent", asyncio.run(read()))
"""
    assert output_of(program, tmp_path) == ["child [(1,)]", "parent [(1,)]"]
