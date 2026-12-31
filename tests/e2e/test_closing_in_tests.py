"""Closing the connection inside Django's `TestCase`, on SQLite.

Django tests SQLite on an in-memory database, whose connection ignores
`close()` (closing it would lose the database). Code that calls
`close_old_connections()`, like Channels' `database_sync_to_async()`, relies
on it: `TestCase` runs each test in a transaction, which closing would end.
djox tests on a file, and must behave the same.
"""

import pytest
from django.db import close_old_connections, connection
from django.test import TestCase, TransactionTestCase

from tests.e2e.library.models import Author

pytestmark = pytest.mark.sqlite_only("Django closes Postgres connections in tests too")


class CloseInsideTestCaseTests(TestCase):
    def test_queries_still_run_after_close_old_connections(self) -> None:
        Author.objects.create(name="Octavia E. Butler")
        close_old_connections()
        assert Author.objects.count() == 1

    def test_queries_still_run_after_close(self) -> None:
        Author.objects.create(name="Octavia E. Butler")
        connection.close()
        assert Author.objects.count() == 1


class CloseOutsideATransactionTests(TransactionTestCase):
    def test_close_really_closes_the_file(self) -> None:
        connection.ensure_connection()
        connection.close()
        assert connection.connection is None
