# Redis cache

djox makes Django's Redis cache faster. Change `BACKEND`:

```python
CACHES = {
    "default": {
        "BACKEND": "djox.cache.RedisCache",  # was: django.core.cache.backends.redis.RedisCache
        "LOCATION": "redis://127.0.0.1:6379",
    }
}
```

- Nothing else changes: `cache.get()`, `set()`, `add()`, `incr()`, `get_many()`...
- What is stored is the same, so you can go back, or change one server at a time.
- It needs `redis-py` 5 or later, as Django's does.

## How much faster

One Redis on the same machine (one computer, only a guide):

| | Django | djox |
|---|---:|---:|
| `cache.get()` | 89 µs | 55 µs |
| of which, processor time | 59 µs | 25 µs |
| `cache.set()` | 94 µs | 58 µs |
| Reads per second, 8 threads | 13,900 | 46,500 |

The rest is the trip to Redis, which nothing here can shorten. So:

- Reading 50 keys with `get_many()` is still about 10 times faster than 50 `get()`.
- With Redis on another machine, each call gains the same microseconds of a longer trip.

## What runs in Rust

`get()`, `get_many()`, `set()`, `add()`, `touch()`, `delete()`,
`delete_many()`, `has_key()`, `incr()` and `decr()`. `redis-py` does the rest,
as before:

- `set_many()`, `clear()`, and anything on `cache._cache.get_client()` such as
  `lock()`, pipelines and scripts.
- Every command, if the settings have something djox doesn't know: TLS
  (`rediss://`), a Unix socket, `max_connections`, a pool class of your own...
  Known ones: `db`, `username`, `password`, `socket_timeout`,
  `socket_connect_timeout`.
- Every command, under gevent or eventlet.

The async methods (`aget()`...) are Django's: they run these on a thread.

## Locks

`cache.add()` is often used as a lock. Deleting it with `cache.delete()` can
remove somebody else's lock, if yours expired while you worked. Use the lock
of `redis-py`, which only releases its own:

```python
client = cache._cache.get_client(write=True)
with client.lock("import-books", timeout=60):
    ...
```

## Where it can differ

- If the connection breaks after sending an `add()` or an `incr()`, djox raises
  `redis.ConnectionError` (or `TimeoutError`). Recent versions of `redis-py`
  send it again, which can count twice, or lose a lock you had just taken.
- A signal (Ctrl-C, Celery's soft time limit) waits for Redis' answer, or for
  `socket_timeout`. `redis-py` 8 sets 5 seconds; with older versions, set it.
- Tools that patch `redis.Redis.execute_command` (some tracing libraries)
  don't see the commands Rust sends.
