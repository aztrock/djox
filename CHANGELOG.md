# Changelog

All notable changes to djox. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Before 1.0, a minor version may break things; each
break comes with a migration note.

## [Unreleased]

### Added

- **`djox.cache.RedisCache`**: Django's Redis cache, with its usual commands sent by Rust. Change `BACKEND` and
  the rest stays the same (`cache.get()`: 89 µs to 55 µs, with less than half the processor time). `redis-py`
  still does locks, pipelines, TLS and errors. The client is a crate of its own, `djox-redis`, without Python.
- **`djox.rest_framework`**: Django REST framework's `ModelSerializer` and `Serializer`, turning objects into
  dicts in Rust. Change the import and `.data` stays the same (50 objects with a nested one: 971 µs to 394 µs).
  Fields with code of their own (`SerializerMethodField`, custom fields) still run in Python, only those.
  With one or two objects, or none, DRF's own code runs: preparing Rust's work would take longer than it saves.
- **`djox.utils`**: the first pieces of `django.utils` in Rust, with Django's answers and names: durations
  (`djox.utils.duration`), `parse_duration()`, `parse_date()`, `parse_time()` and `parse_datetime()`
  (`djox.utils.dateparse`), HTTP dates, ETags, base 36 and 64 and more (`djox.utils.http`), and escaping, slugs,
  wrapping, truncating and number formats (`djox.utils.html`, `text`, `numberformat`). The Rust code is
  a crate of its own, `djox-utils`, that knows nothing about Python (`parse_duration()`: 4.9 µs to 1.1 µs;
  `parse_http_date()`: 2.5 µs to 0.1 µs). Dates in ISO format aren't faster: Python reads those in C.
- **`djox.utils.dateformat`** (`format()`, `time_format()`) and **`djox.utils.encoding`** (`iri_to_uri()`,
  `uri_to_iri()`, `escape_uri_path()`, `filepath_to_uri()`, `repercent_broken_unicode()`), in Rust, with
  Django's answers and errors (`format(moment, "d/m/Y H:i")`: 8.3 µs to 0.93 µs; `iri_to_uri()` of an
  accented path: 1.3 µs to 0.30 µs). `format(naive_datetime, "U")` is left to Django and isn't faster.
- **`Manager.araw()`**: Django's `raw()` for async code. `await Book.objects.araw(sql, params)` gives the
  instances, and `async for` works too. djox runs the SQL and Django builds the instances (columns matched to
  fields, `translations`, extra columns as attributes). `djox.Database.fetch_all_with_columns()` gives the
  column names it needs.
- **`djox.asgi`**: Django's ASGI handler, sending `request_started` and `request_finished` on the event loop
  when that can't block it, instead of hopping to a thread twice per request (an empty async view: 1.3 ms to
  0.16 ms). A request's sync code (a sync view, sync middleware) runs on one of djox's pooled threads instead
  of a new thread per request, so `CONN_MAX_AGE` keeps connections under ASGI too.
- **Quick SQLite reads**: a small async read runs right on the calling thread, stopped after
  `quick_read_limit` (a new option, 1 ms) and sent to a reader then (`aget()`: 174 µs to 52 µs).
- **The fast lane takes more**: `Q()` objects, `exclude()`, and names through foreign keys and one-to-one
  fields (`author__name`), in filters and in `order_by()`.
- **The general fast lane**: a `djox.QuerySet` notes any chain of calls as a recipe, and Django writes the SQL
  once per shape of the chain. `annotate()`, `alias()`, `F()` and Django's other expressions, aggregates
  (`aggregate()` and `aaggregate()` too), `update()` with `F()`, `distinct()`, `values()` with expressions,
  and filters through reverse and many-to-many relations take the fast lane (a `Count()` annotation: 670 µs
  to 148 µs; `aaggregate()`: 465 µs to 173 µs; `aupdate(pages=F("pages") + 1)`: 495 µs to 169 µs).
- **Subqueries on the fast lane**: `Exists()`, `~Exists()`, `Subquery()` with `OuterRef()`, and
  `pk__in=queryset`, when the inner queryset is a djox queryset. The inner recipe's shape is part of the
  query's shape, so Django writes the SQL once (`filter(Exists(...))`: 961 µs to 387 µs sync;
  `pk__in=queryset`: 824 µs to 178 µs).
- **Prefetching on the fast lane**: the query `prefetch_related()` runs for a reverse foreign key (an
  author's books) reuses Django's SQL for its shape and Rust builds the objects (20 books with their
  chapters: 1,260 µs to 840 µs sync). It does the same for a foreign key forwards (the author of each book:
  874 µs to 325 µs sync) and a many-to-many field (the tags of each book: 1,112 µs to 742 µs sync). A
  many-to-many field needs a djox default manager on the related model and a queryset with no calls.
- **`only()` and `defer()` on the fast lane**, sync and async, through `select_related()` too
  (`only("title", "author__name")`). Deferred fields are missing from the objects, as Django leaves them, and
  Django fetches one when it is first read.
- **New objects on the fast lane**: `create()`, `acreate()` and `djox.Model.asave()` of a new object reuse the
  `INSERT` Django wrote for the model's first one (`acreate()`: 502 µs to 269 µs).
- **Quick SQLite writes**: a small async write (`aupdate()` of one row, `acreate()`, a fast `adelete()`) runs
  right on the calling thread, on djox's writer connection, when the writer is free. It never waits for a
  lock, and is stopped after `quick_write_limit` (a new option, 1 ms) and sent to the writer thread then.
- **`djox.atomic()` on SQLite runs on djox's writer connection**: `BEGIN`, the block's statements and `COMMIT`
  run on the event loop's thread when they are quick, with no thread round trip. Django joins the block only
  when code inside needs Django's sync connection (`aget_or_create()`, a nested block, `djox.on_commit()`,
  `sync_to_async()`). `Database.writer_connection()` and `Cursor.execute_quickly()` are what it runs on.
- **TLS on Postgres**: djox's async connections are encrypted and checked like libpq's, with the same
  `OPTIONS` (`sslmode` from `disable` to `verify-full`, `sslrootcert`, `sslcert`, `sslkey`), also as arguments
  of `djox.Database.postgres()`. Built on rustls: nothing to install.
- **Arrays, ranges and `hstore` from async Postgres code**: they come back as a `list`, psycopg's `Range` and
  a `dict`, and lists, ranges and dicts work as parameters, so Django's `ArrayField`, range fields and
  `HStoreField` filter in async code.
- **Tests of async code in a sync transaction** that `TestCase` didn't open (pytest-django's `django_db`,
  `async_to_sync()` inside `atomic()`).

### Changed

- From async code, saving an object of a model with sync `pre_save` or `post_save` receivers runs on a djox
  thread, rather than sending each signal to Django's sync thread.
- Fewer lookups per query: the Python around each query is about half what it was.

### Fixed

- **A program that ends right after an async query** could abort ("Aborted", exit code 134) with its work done:
  a djox thread was still handing over the last answer while Python shut down.
- **Forking after async queries** (gunicorn's `--preload`, Celery): the new process used its parent's pool and
  threads, which don't exist there, and hung. Now it opens its own Postgres pool. With SQLite, which forbids
  this, it is a clear error.
- **`close_old_connections()` inside a `TestCase` on SQLite** no longer breaks the test's transaction: Django's
  in-memory test database ignores `close()`, and now djox's test file does too.
- **Django's connection pool on Postgres** (`"OPTIONS": {"pool": ...}`): djox's idle threads kept their
  connections, up to 16, so they could empty the pool and make other requests fail with `PoolTimeout`. Now a
  thread gives its connection back as soon as its work ends.
- **`asave()` on Django 5.2** takes its options by position again (`await book.asave(False, True)`), with Django's
  deprecation warning. Django 6.0 removed them.
- **`XOR` filters on Postgres**: Django's `XOR` sums `CASE` results whose numbers djox sent as text, so
  Postgres refused them ("operator does not exist: text + text").
- `acreate()` now calls a model's own `save()`.
- An `INSERT ... RETURNING` sent to `fetch_all()` goes straight to SQLite's writer thread, not through a
  reader.

## [0.1.0] - 2026-11-02

The first release.

### Added

- **Django `ENGINE`s**: `djox.backends.sqlite3` (one copy of SQLite in the process, WAL mode, Django's SQL
  functions registered) and `djox.backends.postgresql` (Django's backend for sync code, a Rust pool for async
  code).
- **Async QuerySets**: `aget()`, `acount()`, `async for`, `acreate()`, `aupdate()`, `adelete()`,
  `aget_or_create()`... run on djox's connections, not on Django's worker thread. Anything else falls back to
  Django's own method.
- **`DJOX_MODELS`**, `djox.Manager` and `djox.Model`: put every model, or the ones you choose, on djox, `User`
  included, without changing their code or migrations.
- **The fast lane**: simple queries, sync and async, reuse the SQL Django wrote once per query shape, and Rust
  builds the results (instances, `values()`, `values_list()`, `select_related()`).
- **Transactions**: `djox.atomic()` and `djox.on_commit()` for async code; SQLite writers take turns in asyncio
  instead of sleeping and retrying.
- **Streaming**: `aiterator()` reads a chunk at a time, on a connection of its own.
- **Related objects**: `select_related()` on the fast lane, `prefetch_related()` and
  `djox.aprefetch_related_objects()` off the event loop.
- **Hooks**: `djox.add_hooks()` calls plain functions before and after every statement.
- **Raw SQL**: `djox.Database.sqlite()` and `djox.Database.postgres()`, and `djox.connections[alias]`.
- **`djox[postgres]`**: the extra that installs psycopg 3 for Django's sync code on Postgres (psycopg2 isn't
  supported). djox's async Postgres connections don't support TLS yet.
- Tested on Django 5.2, 6.0 and 6.1, Python 3.11 to 3.14, SQLite and Postgres 15+, with 2,395 of Django's own
  ORM tests ported (2,390 pass).

[0.1.0]: https://github.com/daniprol/djox/releases/tag/v0.1.0
