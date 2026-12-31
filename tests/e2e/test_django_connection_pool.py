"""djox's threads with Django's own connection pool (`"OPTIONS": {"pool": ...}`).

Django's pool has a maximum size, shared by every thread of the process. A
djox thread with no work must not keep one of its connections, or the rest of
the process would run out of them.
"""

import asyncio
from collections.abc import Iterator

import pytest
from asgiref.sync import sync_to_async
from django.db import connection, connections

import djox
from djox import _threads
from djox._request_threads import RequestContext
from tests.e2e.library.models import Author

POOL_SIZE = 2

pytestmark = [
    pytest.mark.django_db(transaction=True),
    pytest.mark.skipif(connection.vendor != "postgresql", reason="Django pools only Postgres connections"),
]


def stop_idle_threads() -> None:
    """Stop djox's idle threads, so the next ones start without connections."""
    while _threads.idle_threads:
        thread = _threads.idle_threads.pop()
        thread.submit(connections.close_all)
        thread.shutdown()


@pytest.fixture(autouse=True)
def small_django_pool(transactional_db: None, monkeypatch: pytest.MonkeyPatch) -> Iterator[None]:
    """Django's pool, with two connections and a short wait for one."""
    stop_idle_threads()
    connection.close()
    # Every thread's connection reads this same dict of settings.
    options = connections.settings["default"]["OPTIONS"]
    monkeypatch.setitem(options, "pool", {"min_size": 1, "max_size": POOL_SIZE, "timeout": 2})
    yield
    stop_idle_threads()
    connection.close()
    connection.close_pool()  # type: ignore[attr-defined]  # only Postgres's wrapper has it


def count_from_djangos_thread() -> int:
    """Count the authors on Django's own sync thread, which then closes its connection."""
    try:
        return Author.objects.count()
    finally:
        connection.close()


async def test_idle_threads_leave_the_pool_to_others() -> None:
    # Six calls at once run on six threads, which are idle afterwards.
    await asyncio.gather(*(Author.objects.aget_or_create(name=f"Author {number}") for number in range(6)))
    # Django's own sync code still finds a connection.
    assert await sync_to_async(count_from_djangos_thread)() == 6


async def test_transactions_give_their_connection_back() -> None:
    async def create_in_a_block(number: int) -> None:
        async with djox.atomic():
            await Author.objects.acreate(name=f"Author {number}")

    await asyncio.gather(*(create_in_a_block(number) for number in range(6)))
    assert await sync_to_async(count_from_djangos_thread)() == 6


async def test_requests_give_their_connection_back() -> None:
    async def request() -> int:
        async with RequestContext():
            return await sync_to_async(Author.objects.count)()

    assert await asyncio.gather(*(request() for _ in range(6))) == [0] * 6
    assert await sync_to_async(count_from_djangos_thread)() == 0
