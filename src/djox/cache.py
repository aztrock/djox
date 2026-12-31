"""Django's Redis cache, with its usual commands sent by Rust.

    CACHES = {
        "default": {
            "BACKEND": "djox.cache.RedisCache",
            "LOCATION": "redis://127.0.0.1:6379",
        }
    }

Django's cache code runs unchanged: the keys, the versions and what is stored
(`pickle`) are the same, so both backends can share a server. Only the last
step changes. Django calls `redis-py`, which spends far more time preparing a
command than Redis answering it; here `execute_command()`, where every
command of `redis-py` ends up, sends the usual ones with Rust.

`redis-py` still does everything else: pipelines, scripts, `lock()`, TLS,
special options, and any command Rust couldn't send or Redis refused, so
retries and exceptions are its own.
"""

import socket
from collections.abc import Callable, Sequence
from contextlib import suppress
from typing import Any

import redis
from django.core.cache.backends import redis as django_redis_backend
from redis.connection import parse_url

from djox import _core

# The commands Django's cache sends one by one.
RUST_COMMANDS = {"GET", "MGET", "SET", "DEL", "EXISTS", "EXPIRE", "PERSIST", "INCRBY"}

# The connection settings Rust knows. With any other (`ssl`, a `retry` of
# your own, `decode_responses`...), `redis-py` sends every command.
RUST_SETTINGS = {
    "host",
    "port",
    "db",
    "username",
    "password",
    "socket_timeout",
    "socket_connect_timeout",
    "driver_info",  # the client's name for `CLIENT LIST` (Django 6.1), which Rust doesn't send
    "parser_class",  # how `redis-py` reads its answers; Rust reads its own
}


class Redis(redis.Redis):
    """`redis-py`'s client, sending the usual commands with Rust."""

    def __init__(self, connection_pool: redis.ConnectionPool, rust_redis: _core.Redis) -> None:
        super().__init__(connection_pool=connection_pool)
        self._rust_redis = rust_redis

    def execute_command(self, *args: Any, **options: Any) -> Any:
        """Run a command, like `execute_command("SET", "key", b"value", "EX", 300)`."""
        name = args[0]
        # `keys` only names the keys again, for `redis-py`'s own client-side cache.
        if name not in RUST_COMMANDS or not options.keys() <= {"keys"}:
            return super().execute_command(*args, **options)  # type: ignore[no-untyped-call]  # redis has no hints for it
        try:
            answer = self._rust_redis.run(*args)
        except _core.CommandNotDoneError:
            pass  # nothing changed in Redis: `redis-py` does it, or raises its own error
        except (redis.ConnectionError, redis.TimeoutError):
            # The connection broke before the answer: the command may have run.
            # `redis-py` sends it again, unless that could do it twice.
            if not _is_safe_to_repeat(args):
                raise
        else:
            # Redis answers these with 0 or 1, and `redis-py` with a `bool`.
            return bool(answer) if name in ("EXPIRE", "PERSIST") else answer
        return super().execute_command(*args, **options)  # type: ignore[no-untyped-call]  # redis has no hints for it


def _is_safe_to_repeat(command: tuple[Any, ...]) -> bool:
    """Whether running the command twice is like running it once.

    Not `INCRBY`, which would count twice. Nor `SET ... NX` (`cache.add()`,
    often used as a lock): the first one would take the lock, and the second
    would say that somebody else has it.
    """
    return command[0] != "INCRBY" and "NX" not in command[3:]


class RedisCacheClient(django_redis_backend.RedisCacheClient):
    """Django's cache client, using djox's `Redis`."""

    # Set by Django's class, but missing from its type hints (django-stubs).
    _servers: Sequence[str]
    _pools: dict[int, redis.ConnectionPool]
    _pool_options: dict[str, Any]
    _client: type[redis.Redis]
    _get_connection_pool: Callable[[bool], redis.ConnectionPool]

    def __init__(self, *args: Any, **options: Any) -> None:
        super().__init__(*args, **options)
        # One client per server, kept: Django makes one for every command.
        self._clients: dict[redis.ConnectionPool, redis.Redis] = {}

    def get_client(self, key: Any = None, *, write: bool = False) -> redis.Redis:
        pool = self._get_connection_pool(write)
        client = self._clients.get(pool)
        if client is None:
            client = self._clients[pool] = self._make_client(pool)
        return client

    def _make_client(self, pool: redis.ConnectionPool) -> redis.Redis:
        rust_redis = None
        for index, known_pool in self._pools.items():
            if known_pool is pool:
                rust_redis = self._make_rust_redis(self._servers[index], pool)
        if rust_redis is None:
            return self._client(connection_pool=pool)
        return Redis(pool, rust_redis)

    def _make_rust_redis(self, server: str, pool: redis.ConnectionPool) -> _core.Redis | None:
        """The server for Rust, or `None` if its settings need `redis-py`."""
        settings = {**self._pool_options, **parse_url(server)}  # type: ignore[no-untyped-call]  # nor for this
        if type(pool) is not redis.ConnectionPool or not settings.keys() <= RUST_SETTINGS:
            return None
        # gevent and eventlet replace Python's sockets, so that waiting for one
        # lets others work. Waiting in Rust would stop them all.
        if socket.socket.__module__ != "socket":
            return None
        # A connection of `redis-py` (not opened) knows the defaults of its version.
        connection = pool.connection_class(**pool.connection_kwargs)
        # Settings of an odd type or size are left for `redis-py` to judge.
        with suppress(TypeError, ValueError, OverflowError):
            return _core.Redis(
                connection.host,
                connection.port,
                connection.db,
                connection.username or None,
                connection.password or None,
                connection.socket_connect_timeout,
                connection.socket_timeout,
            )
        return None


class RedisCache(django_redis_backend.RedisCache):
    """Django's `RedisCache`: the same settings, the same methods, less time."""

    def __init__(self, server: Any, params: dict[str, Any]) -> None:
        super().__init__(server, params)
        self._class = RedisCacheClient
