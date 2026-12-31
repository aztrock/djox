"""`djox.cache.RedisCache`: Django's Redis cache, with its commands sent by Rust.

Most tests need a Redis server: set `DJOX_REDIS_URL` (`redis://localhost:6379`).
They empty its database 9. The tests of a connection that breaks
use a small fake server, as a real one can't be told to hang up.
"""

import os
import pickle
import socket
import subprocess
import sys
import threading
from collections.abc import Callable, Iterator
from concurrent.futures import ThreadPoolExecutor
from typing import Any

import pytest
import redis
from django.core.cache.backends.redis import RedisCache as DjangoRedisCache

from djox import cache as djox_cache
from djox.cache import RedisCache

REDIS_URL = os.environ.get("DJOX_REDIS_URL")
needs_redis = pytest.mark.skipif(REDIS_URL is None, reason="needs a Redis server (DJOX_REDIS_URL)")
DATABASE = 9


def server_url() -> str:
    assert REDIS_URL is not None
    return f"{REDIS_URL.rstrip('/')}/{DATABASE}"


@pytest.fixture
def cache() -> Iterator[RedisCache]:
    server = redis.Redis.from_url(server_url())
    server.flushdb()
    yield RedisCache(server_url(), {})
    server.flushdb()


@pytest.fixture
def no_redis_py(monkeypatch: pytest.MonkeyPatch) -> None:
    forbid_redis_py(monkeypatch)


def forbid_redis_py(monkeypatch: pytest.MonkeyPatch) -> None:
    """Fail if djox's client asks `redis-py` to run a command, so a test can
    say "Rust does this". `redis-py`'s own clients still work."""
    execute_command = redis.Redis.execute_command

    def fail_for_djox(self: redis.Redis, *args: Any, **options: Any) -> Any:
        if isinstance(self, djox_cache.Redis):
            raise AssertionError(f"redis-py ran {args[0]}")
        return execute_command(self, *args, **options)  # type: ignore[no-untyped-call]  # redis has no hints for it

    monkeypatch.setattr(redis.Redis, "execute_command", fail_for_djox)


@needs_redis
def test_rust_runs_the_usual_commands(cache: RedisCache, no_redis_py: None) -> None:
    cache.set("name", {"first": "Ann"}, 300)
    assert cache.get("name") == {"first": "Ann"}
    assert cache.get("missing", "default") == "default"
    assert cache.add("name", 1) is False
    assert cache.add("new", 1) is True
    assert cache.incr("new", 5) == 6
    assert cache.decr("new") == 5
    assert cache.touch("new", 60) is True
    assert cache.touch("new", None) is True
    assert cache.has_key("new") is True
    assert cache.get_many(["name", "new", "missing"]) == {"name": {"first": "Ann"}, "new": 5}
    assert cache.delete("new") is True
    assert cache.delete("new") is False


@needs_redis
@pytest.mark.parametrize(
    "value", [0, -1, 2**70, True, None, "", "ñ", b"\x00\r\n", 1.5, [1, {"a": None}], "x" * 300_000], ids=repr
)
def test_django_and_djox_read_what_the_other_wrote(cache: RedisCache, value: object) -> None:
    django_cache = DjangoRedisCache(server_url(), {})
    cache.set("from-djox", value)
    django_cache.set("from-django", value)
    assert django_cache.get("from-djox") == value
    assert cache.get("from-django") == value
    assert type(cache.get("from-django")) is type(django_cache.get("from-djox"))


@needs_redis
def test_a_timeout_is_kept_by_redis(cache: RedisCache) -> None:
    client = cache._cache.get_client()
    cache.set("minute", 1, 60)
    cache.set("forever", 1, None)
    cache.set("gone", 1, 0)
    assert 58 <= client.ttl(":1:minute") <= 60
    assert client.ttl(":1:forever") == -1
    assert cache.get("gone") is None


@needs_redis
def test_a_refused_command_raises_redis_pys_error(cache: RedisCache) -> None:
    cache.set("text", "not a number")
    with pytest.raises(redis.ResponseError, match="not an integer"):
        cache.incr("text")
    # And the cache still works.
    assert cache.get("text") == "not a number"


@needs_redis
def test_redis_py_does_everything_else(cache: RedisCache) -> None:
    client = cache._cache.get_client(write=True)
    assert isinstance(client, redis.Redis)
    cache.set_many({"a": 1, "b": 2}, 60)  # a pipeline
    assert cache.get_many(["a", "b"]) == {"a": 1, "b": 2}
    with client.lock("lock", timeout=5):
        assert client.exists("lock") == 1
    assert client.exists("lock") == 0
    assert client.set("c", "old") is True
    assert client.set("c", "new", get=True) == b"old"


@needs_redis
def test_only_one_thread_gets_a_lock(cache: RedisCache) -> None:
    """`cache.add()` is how many projects take a lock."""

    def take_locks(_: int) -> int:
        taken = 0
        for number in range(200):
            taken += cache.add(f"lock-{number}", 1, 60)
        return taken

    with ThreadPoolExecutor(8) as threads:
        assert sum(threads.map(take_locks, range(8))) == 200


@needs_redis
def test_threads_get_their_own_answers(cache: RedisCache) -> None:
    for number in range(8):
        cache.set(str(number), [number] * 1000)

    def read(number: int) -> bool:
        return all(cache.get(str(number)) == [number] * 1000 for _ in range(200))

    with ThreadPoolExecutor(8) as threads:
        assert all(threads.map(read, range(8)))


@needs_redis
def test_a_connection_redis_closed_is_replaced(cache: RedisCache, monkeypatch: pytest.MonkeyPatch) -> None:
    cache.set("count", 1)
    server = redis.Redis.from_url(server_url())
    connections = [client for client in server.client_list() if client["db"] == str(DATABASE)]
    for connection in connections:
        server.client_kill_filter(_id=connection["id"], skipme=True)
    forbid_redis_py(monkeypatch)
    assert cache.incr("count") == 2


@needs_redis
@pytest.mark.skipif(not hasattr(os, "fork"), reason="needs fork()")
def test_a_forked_process_opens_its_own_connections() -> None:
    """gunicorn `--preload` loads Django, then copies the process. Copies that
    shared a connection would read each other's answers."""
    program = f"""
import os, sys
from djox.cache import RedisCache
cache = RedisCache({server_url()!r}, {{}})
for number in range(4):
    cache.set(f"fork-{{number}}", number)
children = []
for number in range(4):
    child = os.fork()
    if child == 0:
        right = all(cache.get(f"fork-{{number}}") == number for _ in range(500))
        os._exit(0 if right else 1)
    children.append(child)
right = all(cache.get("fork-0") == 0 for _ in range(500))
failures = [child for child in children if os.waitpid(child, 0)[1] != 0]
sys.exit(0 if right and not failures else 1)
"""
    assert subprocess.run([sys.executable, "-c", program], timeout=60).returncode == 0


@pytest.mark.parametrize(
    ("server", "options"),
    [
        ("rediss://localhost", {}),
        ("unix:///tmp/redis.sock", {}),
        ("redis://localhost?decode_responses=True", {}),
        ("redis://localhost", {"max_connections": 5}),
        ("redis://localhost", {"pool_class": "redis.BlockingConnectionPool"}),
        ("redis://localhost", {"socket_timeout": -1}),
    ],
)
def test_other_settings_are_left_to_redis_py(server: str, options: dict[str, Any]) -> None:
    client = RedisCache(server, {"OPTIONS": options})._cache.get_client()
    assert type(client) is redis.Redis


@pytest.mark.parametrize(
    ("server", "options"),
    [
        ("redis://localhost", {}),
        ("redis://ann:p%40ss@localhost:6380/2", {}),
        ("redis://localhost?socket_timeout=2", {"db": 3, "socket_connect_timeout": 1.5}),
    ],
)
def test_the_usual_settings_use_rust(server: str, options: dict[str, Any]) -> None:
    client = RedisCache(server, {"OPTIONS": options})._cache.get_client()
    assert type(client) is djox_cache.Redis


def test_sockets_replaced_by_gevent_are_left_to_redis_py(monkeypatch: pytest.MonkeyPatch) -> None:
    replaced_socket = type("socket", (socket.socket,), {"__module__": "gevent._socket3"})
    monkeypatch.setattr(socket, "socket", replaced_socket)
    client = RedisCache("redis://localhost", {})._cache.get_client()
    assert type(client) is redis.Redis


class HangingUpServer:
    """Counts the commands it receives, and hangs up without answering."""

    def __init__(self) -> None:
        self.listener = socket.create_server(("127.0.0.1", 0))
        self.url = f"redis://127.0.0.1:{self.listener.getsockname()[1]}"
        self.received: list[bytes] = []
        threading.Thread(target=self._serve, daemon=True).start()

    def _serve(self) -> None:
        while True:
            try:
                connection, _ = self.listener.accept()
            except OSError:  # the test ended
                return
            with connection:
                self.received.append(connection.recv(1000))


@pytest.fixture
def hanging_up_server() -> Iterator[HangingUpServer]:
    server = HangingUpServer()
    yield server
    server.listener.close()


@pytest.mark.parametrize("run", [lambda client: client.incrby("n", 1), lambda client: client.set("n", 1, nx=True)])
def test_a_command_that_may_have_run_is_not_sent_twice(
    hanging_up_server: HangingUpServer, run: Callable[[redis.Redis], object], no_redis_py: None
) -> None:
    client = RedisCache(hanging_up_server.url, {})._cache.get_client()
    with pytest.raises(redis.ConnectionError):
        run(client)
    assert len(hanging_up_server.received) == 1


def test_a_read_whose_answer_was_lost_is_done_by_redis_py(
    hanging_up_server: HangingUpServer, monkeypatch: pytest.MonkeyPatch
) -> None:
    value = pickle.dumps("value")
    monkeypatch.setattr(redis.Redis, "execute_command", lambda self, *args, **options: value)
    assert RedisCache(hanging_up_server.url, {}).get("name") == "value"


def test_without_a_server_the_error_is_redis_pys() -> None:
    cache = RedisCache("redis://127.0.0.1:1", {})
    with pytest.raises(redis.ConnectionError):
        cache.get("name")
