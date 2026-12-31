"""Type hints for the Rust extension `djox._core` (see `src/*.rs`)."""

import asyncio
import datetime
import decimal
import uuid
from collections.abc import Callable, Iterable, Iterator, Mapping, Sequence
from os import PathLike
from types import TracebackType
from typing import Any, Protocol, Self, TypeAlias

from typing_extensions import Buffer

class RangeLike(Protocol):
    """psycopg's `Range` (what Django's range fields hold), seen by its parts. psycopg is optional."""

    @property
    def lower(self) -> Any: ...
    @property
    def upper(self) -> Any: ...
    @property
    def bounds(self) -> str: ...
    @property
    def isempty(self) -> bool: ...

# What a query parameter can be (see `src/values.rs`). A list or tuple is a
# Postgres array, a dict an `hstore`, a psycopg `Range` a range.
Parameter: TypeAlias = (
    bool
    | int
    | float
    | str
    | bytes
    | bytearray
    | memoryview
    | datetime.datetime
    | datetime.date
    | datetime.time
    | decimal.Decimal
    | uuid.UUID
    | datetime.timedelta
    | list[Any]
    | tuple[Any, ...]
    | dict[Any, Any]
    | RangeLike
    | None
)
# What a row value can be: SQLite's storage classes, and the typed values Postgres returns.
RowValue: TypeAlias = (
    int
    | float
    | str
    | bytes
    | bool
    | decimal.Decimal
    | datetime.datetime
    | datetime.date
    | datetime.time
    | datetime.timedelta
    | uuid.UUID
    | list[Any]
    | dict[str, str | None]
    | RangeLike
    | None
)
# A row, as `fetch_all()` and the cursors return it.
Row: TypeAlias = tuple[RowValue, ...]
# The parameters of one statement, for a `Cursor`: `%s` with a sequence, `%(name)s` with a mapping.
Parameters: TypeAlias = Sequence[Parameter] | Mapping[str, Parameter]

# The version of the SQLite bundled in djox, like "3.54.1".
sqlite_version: str

class Database:
    """A database used from async code. Make one with a backend's constructor,
    like `Database.sqlite("app.sqlite3")`, or get one from Django's settings
    with `djox.connections["default"]`.

    SQL uses Django's `%s` placeholders; write `%%` for a literal `%`.

    The query methods send the statement right away and return an
    `asyncio.Future` to await. Statements sent at the same moment may run at
    the same time (on SQLite's readers, or a Postgres pool's connections):
    await one before sending the next when their order matters. Await it, or pass it to `asyncio.gather()`; to
    run it as a task, use `asyncio.ensure_future()` (not `create_task()`,
    which only takes coroutines).
    """

    @staticmethod
    def sqlite(
        path: str | PathLike[str],
        *,
        readers: int | None = None,
        timeout: float = 5.0,
        quick_read_limit: float = 0.001,
        quick_write_limit: float = 0.001,
        prepare: Callable[[Connection], object] | None = None,
    ) -> Database:
        """Open a SQLite database file (created if missing) and put it in WAL mode.

        Writes run one at a time on one writer connection; reads run in
        parallel on `readers` reader connections (default: one per CPU core,
        at most 4; 0 means the writer runs everything). `timeout` is how many
        seconds to wait for a lock held by another connection. In-memory
        databases raise `ValueError`: their connections can't share data.

        A small read runs right away on the calling thread (a *quick read*):
        for a small query, the trip to a reader thread takes longer than the
        query. `quick_read_limit` is the most seconds it may run there before
        it goes to a reader instead; 0 turns quick reads off.
        `quick_write_limit` is the same for a small write (a *quick write*),
        which runs on the writer connection itself; otherwise it goes to the
        writer thread.

        `prepare`, if given, is called with each new connection before it
        starts working, to register SQL functions or run `PRAGMA`s. The
        connection is only lent: it can't be used after `prepare` returns.
        """

    @staticmethod
    def postgres(
        connection: str,
        *,
        pool_size: int = 10,
        time_zone: str | None = None,
        sslmode: str | None = None,
        sslrootcert: str | None = None,
        sslcert: str | None = None,
        sslkey: str | None = None,
    ) -> Database:
        """Open a pool of connections to a Postgres server.

        `connection` is a URL (`"postgresql://user:password@localhost:5432/app"`)
        or libpq's `key=value` words (`"host=localhost dbname=app"`). At most
        `pool_size` connections are open at once; each statement runs on a
        free one. `time_zone` sets the session's time zone, like Django does.
        `sslmode` (`"disable"`, `"prefer"`, `"require"`, `"verify-ca"`,
        `"verify-full"`...), `sslrootcert` (a PEM file, or `"system"`),
        `sslcert` and `sslkey` are libpq's TLS settings.
        One connection opens right away, so wrong settings fail here.
        """

    def fetch_all(self, sql: str, parameters: Sequence[Parameter] | None = None) -> asyncio.Future[list[Row]]:
        """Run a query and return all its rows. A statement that writes
        (like `INSERT ... RETURNING`) still works: it runs on the writer."""

    def fetch_all_with_columns(
        self, sql: str, parameters: Sequence[Parameter] | None = None
    ) -> asyncio.Future[tuple[list[str], list[Row]]]:
        """Like `fetch_all()`, but returns `(columns, rows)`: the column names
        as the query named them, then the rows."""

    def fetch_one(self, sql: str, parameters: Sequence[Parameter] | None = None) -> asyncio.Future[Row | None]:
        """Run a query and return its first row, or `None`."""

    def stream_rows(
        self, sql: str, parameters: Sequence[Parameter] | None = None, *, chunk_size: int = 2000
    ) -> RowStream:
        """Run a query and hand its rows over `chunk_size` at a time. The
        stream reads on a connection of its own, so other statements never
        wait for it. Only queries that read can be streamed."""

    def execute(self, sql: str, parameters: Sequence[Parameter] | None = None) -> asyncio.Future[Executed]:
        """Run a statement that changes data."""

    def execute_many(self, sql: str, parameter_lists: Iterable[Sequence[Parameter]]) -> asyncio.Future[Executed]:
        """Run a statement once per list of parameters, in one transaction:
        either all of them are kept or none is."""

    def close(self) -> None:
        """Close the database. Statements already sent still finish; new ones
        raise `DatabaseClosedError`. Closing twice does nothing."""

    def keep_forever(self) -> None:
        """Never free this database: for a forked process, whose copy of it
        belongs to its parent (see `djox._connections`)."""

    def writer_connection(self) -> Connection:
        """A `Connection` on SQLite's writer connection itself, for
        `djox.atomic()`. While a transaction is open on it, no other statement
        runs on the writer; its cursors can run small statements right away
        (`Cursor.execute_quickly()`). Closing it rolls back its open
        transaction and leaves the writer open. Postgres: `NotSupportedError`."""

    @property
    def closed(self) -> bool:
        """Whether `close()` was called."""

    @property
    def backend(self) -> str:
        """The backend's short name: `"sqlite"` or `"postgres"`."""

    def __enter__(self) -> Self: ...
    def __exit__(
        self,
        exception_type: type[BaseException] | None,
        exception: BaseException | None,
        traceback: TracebackType | None,
    ) -> None: ...

class RowStream:
    """The rows of one query, a chunk at a time (from `Database.stream_rows()`).

    When it is garbage collected, its connection is let go, even if not
    every row was read.
    """

    @property
    def chunk_size(self) -> int:
        """The most rows a chunk has."""

    def next_chunk(self) -> asyncio.Future[list[Row]]:
        """The next chunk of rows. A chunk with fewer than `chunk_size` rows
        is the last one; asking again raises `DatabaseClosedError`."""

class Executed:
    """What a statement that changes data gives back."""

    @property
    def rows_affected(self) -> int:
        """How many rows the statement inserted, changed or deleted."""

    @property
    def last_insert_id(self) -> int:
        """The id of the last inserted row (SQLite's `rowid`; 0 on Postgres)."""

class AggregateClass(Protocol):
    """What `Connection.create_aggregate()` takes: a class whose instances
    have `step(*arguments)` and `finalize()`."""

    def __call__(self) -> Any: ...

class Connection:
    """One SQLite connection for sync code, shaped like Python's
    `sqlite3.Connection`, on the SQLite bundled in djox. Django's sync ORM uses
    it through `"ENGINE": "djox.backends.sqlite3"`.

    Every method blocks the calling thread until SQLite is done, but lets
    other Python threads run meanwhile.
    """

    @staticmethod
    def sqlite(path: str | PathLike[str], *, timeout: float = 5.0) -> Connection:
        """Open a SQLite database file (created if missing) and put it in WAL
        mode. `":memory:"` opens a private in-memory database."""

    def cursor(self) -> Cursor:
        """A new cursor."""

    def execute(self, sql: str, parameters: Parameters | None = None) -> Cursor:
        """Shortcut for `connection.cursor().execute(sql, parameters)`."""

    def executemany(self, sql: str, parameter_lists: Iterable[Parameters]) -> Cursor:
        """Shortcut for `connection.cursor().executemany(sql, parameter_lists)`."""

    def commit(self) -> None:
        """Commit the open transaction, if there is one."""

    def rollback(self) -> None:
        """Roll back the open transaction, if there is one."""

    def close(self) -> None:
        """Close the connection; an open transaction is rolled back. Closing twice does nothing."""

    @property
    def closed(self) -> bool:
        """Whether `close()` was called."""

    @property
    def in_transaction(self) -> bool:
        """Whether a transaction is open."""

    autocommit: bool
    """`True` (the default): each statement commits on its own, unless you run
    `BEGIN`. `False`: a write opens a transaction that stays open until
    `commit()` or `rollback()`."""

    def create_function(
        self, name: str, argument_count: int, function: Callable[..., Any], *, deterministic: bool = False
    ) -> None:
        """Register a Python function that SQL can call. `argument_count` -1 means any number."""

    def create_aggregate(self, name: str, argument_count: int, aggregate_class: AggregateClass) -> None:
        """Register a Python aggregate class, with `step(*arguments)` and `finalize()`."""

    def getlimit(self, category: int) -> int:
        """One of SQLite's limits, like `sqlite3.SQLITE_LIMIT_VARIABLE_NUMBER`."""

    def setlimit(self, category: int, limit: int) -> int:
        """Change one of SQLite's limits for this connection; returns the old value."""

class Cursor:
    """Runs statements on a `Connection` and hands back their rows (PEP 249).

    Placeholders follow Django: with a sequence of parameters write `%s`, with
    a mapping write `%(name)s`, and in both cases `%%` for a literal `%`.
    Without parameters the SQL runs exactly as written.
    """

    arraysize: int
    """How many rows `fetchmany()` returns by default (1)."""

    def execute(self, sql: str, parameters: Parameters | None = None) -> Self:
        """Run a statement. Returns the cursor."""

    def execute_quickly(self, sql: str, parameters: Parameters | None = None) -> bool:
        """Run a statement right away if that needs no waiting, and return
        `True` (fetch its rows as after `execute()`); `False` if it didn't run.
        Only a connection from `Database.writer_connection()` runs statements
        quickly; any other returns `False`."""

    def executemany(self, sql: str, parameter_lists: Iterable[Parameters]) -> Self:
        """Run an `INSERT`, `UPDATE`, `DELETE` or `REPLACE` once per item. Returns the cursor."""

    def fetchone(self) -> Row | None:
        """The next row, or `None`."""

    def fetchmany(self, size: int | None = None) -> list[Row]:
        """The next `size` rows (default: `arraysize`)."""

    def fetchall(self) -> list[Row]:
        """All the remaining rows."""

    def close(self) -> None:
        """Close the cursor."""

    @property
    def description(self) -> tuple[tuple[str, None, None, None, None, None, None], ...] | None:
        """One 7-tuple per column (only the name is filled), or `None` for a statement without rows."""

    @property
    def rowcount(self) -> int:
        """How many rows the last `INSERT`, `UPDATE`, `DELETE` or `REPLACE` changed, or -1."""

    @property
    def lastrowid(self) -> int | None:
        """The id of the last inserted row."""

    @property
    def connection(self) -> Connection:
        """The connection this cursor runs statements on."""

    def setinputsizes(self, *sizes: object) -> None: ...
    def setoutputsize(self, *arguments: object) -> None: ...
    def __iter__(self) -> Iterator[Row]: ...
    def __next__(self) -> Row: ...

class CommandNotDoneError(Exception):
    """The command changed nothing in Redis: it wasn't sent, or Redis refused it."""

class Redis:
    """A Redis server, for `djox.cache`. It connects when needed, from any thread."""

    def __init__(
        self,
        host: str,
        port: int,
        database: int,
        username: str | None,
        password: str | None,
        connect_timeout: float | None,
        answer_timeout: float | None,
    ) -> None:
        """The timeouts are in seconds; `None` waits forever."""

    def run(self, name: str, *arguments: str | bytes | int) -> Any:
        """Run a command, like `run("SET", "key", b"value", "EX", 300)`, and
        return its answer as `redis-py` does. Raises `CommandNotDoneError`, or
        `redis-py`'s `ConnectionError` and `TimeoutError` if it may have run."""

class SerializerPlan:
    """How one DRF serializer's objects become dicts (`djox.rest_framework`), in Rust."""

    def __init__(self, fields: Sequence[tuple[str, Any, Sequence[str], tuple[Any, ...]]]) -> None:
        """One tuple per readable field: `(field_name, field, source_attributes,
        kind)`; `djox/rest_framework/_plan.py` chooses the kinds."""

    def represent(self, instance: Any) -> dict[str, Any]:
        """The dict of one object, like `to_representation()`."""

    def represent_many(self, objects: Iterable[Any]) -> list[dict[str, Any]]:
        """The dict of each object, in order."""

class ResultBuilder:
    """Turns result rows into what a `QuerySet` returns, for the fast lane
    (`djox._fast_lane`): model instances (what Django's `from_db()` would
    make), tuples (`values_list()`) or dicts (`values()`), built in Rust."""

    def __init__(
        self,
        names: Sequence[str],
        converters: Sequence[tuple[Sequence[Callable[[Any, Any, Any], Any]], Any] | None],
        conversions: Sequence[tuple[Any, ...] | None],
        connection: Any,
        model: type[Any] | None = None,
        model_state: type[Any] | None = None,
        related: Sequence[RelatedModel] = (),
    ) -> None:
        """`names`: per column, the attribute of an instance or the key of a
        dict. `converters`: per column, `None` or `(functions, expression)`,
        like Django's `get_converters()`. `conversions`: per column, `None` or
        the Rust conversion doing the same (`djox._fast_lane.conversions`).
        `model` and `model_state` are needed for `instances()` only.
        `related`: the models `select_related()` adds; the model's own columns
        end where the first one's begin."""

    def instances(self, rows: list[Row], alias: str, fetch_mode: Any = None) -> list[Any]:
        """One model instance per row, from the database `alias`, with its
        `select_related()` objects cached on it."""

    def tuples(self, rows: list[Row]) -> list[tuple[Any, ...]]:
        """One tuple of converted values per row."""

    def dicts(self, rows: list[Row]) -> list[dict[str, Any]]:
        """One dict of converted values per row, keyed by `names`."""

    @property
    def column_count(self) -> int:
        """How many columns each row must have."""

class RelatedModel:
    """A model `select_related()` adds to each instance a `ResultBuilder`
    makes, like the author of a book: where its columns are in the row, and
    Django's functions that cache it on its parent (and the parent on it)."""

    def __init__(
        self,
        model: type[Any],
        first_column: int,
        end_column: int,
        primary_key_column: int,
        set_on_parent: Callable[[Any, Any], Any],
        set_on_related: Callable[[Any, Any], Any],
        related: Sequence[RelatedModel] = (),
    ) -> None:
        """Its columns are `row[first_column:end_column]`; a `NULL` at
        `primary_key_column` means no related object. `related`: the models
        `select_related()` adds to this one in turn."""

# The exceptions follow PEP 249, like Python's `sqlite3`.

class Error(Exception):
    """Base class for all djox errors."""

class InterfaceError(Error):
    """A problem with djox itself rather than with the database."""

class DatabaseClosedError(InterfaceError):
    """The database or connection was closed."""

class DatabaseError(Error):
    """Base class for errors reported by the database."""

class DataError(DatabaseError):
    """A value doesn't fit its column."""

class OperationalError(DatabaseError):
    """The database could not run the statement: a syntax error, a missing table, a lock timeout..."""

class IntegrityError(DatabaseError):
    """A constraint failed: a duplicate unique value, a missing foreign key row..."""

class InternalError(DatabaseError):
    """The database's own state is broken."""

class ProgrammingError(DatabaseError):
    """The caller's mistake: a wrong number of parameters, a statement that returns rows sent to execute()..."""

class NotSupportedError(DatabaseError):
    """The database doesn't support this."""

# When a program ends or forks (see `src/threads.rs`).
def finish_answers() -> None: ...
def forget_threads_after_fork() -> None: ...

# `djox.utils.duration` and `djox.utils.dateparse` (see `src/utils/`)
def duration_string(duration: datetime.timedelta) -> str: ...
def duration_iso_string(duration: datetime.timedelta) -> str: ...
def duration_microseconds(delta: datetime.timedelta) -> int: ...
def parse_duration(value: str) -> datetime.timedelta | None: ...
def parse_date(value: str) -> datetime.date | None: ...
def parse_time(value: str) -> datetime.time | None: ...
def parse_datetime(value: str) -> datetime.datetime | None: ...

# `djox.utils.http` (see `src/utils/http.rs`)
def http_date(epoch_seconds: float | None = None) -> str: ...
def parse_http_date(date: str) -> int: ...
def parse_http_date_safe(date: object) -> int | None: ...
def base36_to_int(s: str | bytes | bytearray) -> int: ...
def int_to_base36(i: int) -> str: ...
def urlsafe_base64_encode(s: Buffer) -> str: ...
def urlsafe_base64_decode(s: str) -> bytes: ...
def parse_etags(etag_str: str) -> list[str]: ...
def quote_etag(etag_str: str) -> str: ...
def is_same_domain(host: str, pattern: str | None) -> bool: ...
def escape_leading_slashes(url: str) -> str: ...
def content_disposition_header(as_attachment: object, filename: str | None) -> str | None: ...

# `djox.utils.html` (see `src/utils/html.rs`)
def escape(text: str) -> str: ...
def escapejs(value: str, high_control_characters: bool) -> str: ...
def linebreaks(value: str, autoescape: bool) -> str: ...
def avoid_wrapping(value: str) -> str: ...
def strip_spaces_between_tags(value: str) -> str: ...

# `djox.utils.text` (see `src/utils/text.rs`)
def capfirst(text: str) -> str: ...
def normalize_newlines(text: str) -> str: ...
def letters_to_digits(lowercase_phone: str) -> str: ...
def space_before_capitals(value: str) -> str: ...
def wrap(text: str, width: int) -> str: ...
def get_valid_filename(name: str) -> str | None: ...
def slugify(normalized_text: str) -> str: ...
def smart_split(text: str) -> list[str]: ...
def unescape_string_literal(literal: str) -> str | None: ...
def kept_chars(text: str, length: int, marker_text: str) -> str | None: ...
def first_words(text: str, length: int) -> tuple[str, bool]: ...

# `djox.utils.numberformat` (see `src/utils/numberformat.rs`)
def format_number(
    number_text: str,
    decimal_separator: str,
    decimal_positions: int | None,
    grouping: list[int],
    thousand_separator: str,
) -> str | None: ...

# `djox.utils.dateformat` (see `src/utils/dateformat.rs`)
def format_moment(
    format_string: str,
    date: tuple[int, int, int] | None,
    time: tuple[int, int, int, int] | None,
    time_zone: tuple[int, str, bool, bool] | None,
    translate: Callable[[str | None, str], str],
) -> str | None: ...

# `djox.utils.encoding` (see `src/utils/encoding.rs`)
def iri_to_uri(iri: str) -> str: ...
def uri_to_iri(uri: bytes) -> str: ...
def escape_uri_path(path: str) -> str: ...
def filepath_to_uri(path: str) -> str: ...
def repercent_broken_unicode(path: bytes) -> bytes: ...
