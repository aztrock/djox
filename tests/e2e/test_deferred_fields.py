"""`only()` and `defer()` on the fast lane: objects without some of their fields.

A list page rarely needs every column. `only("title")` asks for just the
title (and the primary key, which Django always adds), and `defer("text")`
for everything but the text. The fields left out are *deferred*: the object
doesn't have them yet, and Django fetches one with a query of its own the
first time the program reads it.

Each test checks that the objects are exactly Django's (computed with the
fast lane off, `djangos()`), missing fields included.
"""

from collections.abc import Callable, Iterator
from typing import Any

import pytest
from asgiref.sync import sync_to_async
from django.core.exceptions import FieldDoesNotExist, FieldError
from django.db import connection, models
from django.db.models import Count, Prefetch
from django.test.utils import CaptureQueriesContext

from djox._fast_lane import statements
from djox._fast_lane.statements import Statement
from tests.e2e.library.models import Author, Biography, Book, Edition, Publisher
from tests.e2e.test_fast_lane import PUBLISHED, djangos

# A function that makes a fresh queryset. `Any`: django-stubs types the
# querysets as Django's, without djox's attributes.
MakeQuerySet = Callable[[], Any]

pytestmark = pytest.mark.django_db(transaction=True)


@pytest.fixture(autouse=True)
def no_statements_yet() -> Iterator[None]:
    """Each test starts with the fast lane knowing no shape yet."""
    statements.statements.clear()
    yield
    statements.statements.clear()


@pytest.fixture
def library() -> None:
    """Two authors (one with a biography), three books, and four editions
    (two without a publisher), written with Django's sync ORM."""
    herbert = Author.objects.create(name="Frank Herbert")
    austen = Author.objects.create(name="Jane Austen")
    Biography.objects.create(author=herbert, text="Born in Tacoma.")
    ace = Publisher.objects.create(name="Ace")
    for title, pages, author in [("Dune", 412, herbert), ("Dune Messiah", 256, herbert), ("Emma", 474, austen)]:
        Book.objects.create(title=title, pages=pages, price="9.99", published=PUBLISHED, author=author)
    dune = Book.objects.get(title="Dune")
    Edition.objects.create(book=dune, publisher=ace, number=1)
    Edition.objects.create(book=dune, publisher=ace, number=2)
    Edition.objects.create(book=dune, publisher=None, number=3)
    Edition.objects.create(book=Book.objects.get(title="Emma"), publisher=None, number=1)
    statements.statements.clear()  # the tests count the statements of their own queries


def everything_loaded(instance: models.Model | None) -> Any:
    """What `instance` holds, without fetching anything: its loaded values (a
    deferred field is simply missing), its state, and the same for each
    related object cached on it."""
    if instance is None:
        return None
    values = {name: value for name, value in instance.__dict__.items() if name != "_state"}
    related = {}
    for name, related_instance in instance._state.fields_cache.items():
        # The way back of a one-to-one leads to where we came from: its key is enough.
        is_way_back = isinstance(instance, Biography)
        related[name] = related_instance.pk if is_way_back else everything_loaded(related_instance)
    return {
        "model": type(instance),
        "values": values,
        "deferred": instance.get_deferred_fields(),
        "state": (instance._state.db, instance._state.adding),
        "related": related,
    }


def fast_statements() -> list[Statement]:
    """The statements the fast lane kept (shapes it runs itself)."""
    return [found for found in statements.statements.values() if isinstance(found, Statement)]


DEFERRED_QUERYSETS: dict[str, MakeQuerySet] = {
    "only": lambda: Book.objects.only("title").order_by("pk"),
    "only, several fields in another order": lambda: Book.objects.only("price", "title").order_by("pk"),
    "only the primary key": lambda: Book.objects.only("pk").order_by("pk"),
    "only a foreign key": lambda: Book.objects.only("author").order_by("pk"),
    "the last only() wins": lambda: Book.objects.only("title").only("pages").order_by("pk"),
    "defer": lambda: Book.objects.defer("title", "published").order_by("pk"),
    "defer adds to defer": lambda: Book.objects.defer("title").defer("pages").order_by("pk"),
    "defer after only": lambda: Book.objects.only("title", "pages").defer("pages").order_by("pk"),
    "defer(None) forgets every deferral": lambda: Book.objects.defer("title").defer(None).order_by("pk"),
    "filters on a deferred field": lambda: Book.objects.only("title").filter(pages__gt=300).order_by("-pages"),
    "a slice": lambda: Book.objects.only("title").order_by("title")[1:3],
    "an annotation": lambda: Author.objects.only("id").annotate(book_count=Count("books")).order_by("pk"),
    "select_related, whole": lambda: Book.objects.select_related("author").defer("title", "published").order_by("pk"),
    "select_related, both sides": lambda: (
        Book.objects.select_related("author").only("title", "author__id").order_by("pk")
    ),
    "select_related, the related side": lambda: (
        Edition.objects.select_related("book").defer("book__title", "book__price").order_by("pk")
    ),
    "select_related, two levels": lambda: (
        Edition.objects.select_related("book__author")
        .only("number", "book__title", "book__author__name")
        .order_by("pk")
    ),
    "select_related, two relations, one of them empty": lambda: (
        Edition.objects.select_related("publisher", "book")
        .only("number", "publisher__name", "book__pages")
        .order_by("pk")
    ),
    "select_related, a one-to-one backwards": lambda: (
        Author.objects.select_related("biography").only("name", "biography__author").order_by("pk")
    ),
    # The list view of a real project (CRWave): one page of a client's rows, newest first.
    "a list page": lambda: (
        Edition.objects.select_related("book")
        .filter(book__author__name="Frank Herbert")
        .only("number", "book__title")
        .order_by("-id")[1 : 1 + 2 + 1]
    ),
}

deferred_querysets = pytest.mark.parametrize(
    "make_queryset", DEFERRED_QUERYSETS.values(), ids=DEFERRED_QUERYSETS.keys()
)


@deferred_querysets
@pytest.mark.usefixtures("library")
def test_sync_code_gets_djangos_objects(make_queryset: MakeQuerySet) -> None:
    expected = djangos(lambda: [everything_loaded(instance) for instance in make_queryset()])
    queryset = make_queryset()
    assert [everything_loaded(instance) for instance in queryset] == expected
    assert queryset._recipe is not None, "the fast lane ran it: Django's Query was never built"
    assert len(fast_statements()) == 1


@deferred_querysets
@pytest.mark.usefixtures("library")
async def test_async_code_gets_djangos_objects(make_queryset: MakeQuerySet) -> None:
    expected = await sync_to_async(djangos)(lambda: [everything_loaded(instance) for instance in make_queryset()])
    assert [everything_loaded(instance) async for instance in make_queryset()] == expected
    assert [everything_loaded(instance) async for instance in make_queryset().aiterator(chunk_size=2)] == expected
    assert len(fast_statements()) == 1


@deferred_querysets
@pytest.mark.usefixtures("library")
def test_the_sql_is_djangos(make_queryset: MakeQuerySet) -> None:
    with CaptureQueriesContext(connection) as from_django:
        djangos(lambda: list(make_queryset()))
    with CaptureQueriesContext(connection) as from_djox:
        list(make_queryset())  # Django writes the SQL of the shape
        list(make_queryset())  # the fast lane reuses it
    [expected] = [query["sql"] for query in from_django.captured_queries]
    assert [query["sql"] for query in from_djox.captured_queries] == [expected, expected]


@pytest.mark.usefixtures("library")
def test_reading_a_deferred_field_fetches_it_once() -> None:
    dune = Book.objects.only("title").get(title="Dune")
    with CaptureQueriesContext(connection) as captured:
        assert dune.title == "Dune"
    assert captured.captured_queries == [], "the title was loaded"
    with CaptureQueriesContext(connection) as captured:
        assert dune.pages == 412
        assert dune.pages == 412
    assert len(captured.captured_queries) == 1, "one query for the pages, then they are kept"
    assert "pages" not in dune.get_deferred_fields()


@pytest.mark.usefixtures("library")
def test_reading_a_deferred_field_of_a_related_object_fetches_it() -> None:
    dune = Book.objects.select_related("author").only("title", "author__id").get(title="Dune")
    with CaptureQueriesContext(connection) as captured:
        assert dune.author.name == "Frank Herbert"
    assert len(captured.captured_queries) == 1


@pytest.mark.usefixtures("library")
def test_saving_writes_only_the_loaded_fields() -> None:
    # Django's `save()` leaves deferred fields out of the `UPDATE`, so a
    # change someone else made to them meanwhile is not undone.
    dune = Book.objects.only("title").get(title="Dune")
    Book.objects.filter(pk=dune.pk).update(pages=1)
    dune.title = "Dune (1965)"
    dune.save()
    saved = Book.objects.get(pk=dune.pk)
    assert (saved.title, saved.pages) == ("Dune (1965)", 1)


@pytest.mark.usefixtures("library")
def test_a_shape_is_reused_with_new_values_but_not_with_other_fields() -> None:
    assert Book.objects.only("title").get(title="Dune").title == "Dune"
    assert Book.objects.only("title").get(title="Emma").title == "Emma"
    assert len(fast_statements()) == 1, "same fields, another value"
    assert Book.objects.only("pages").get(title="Emma").pages == 474
    assert Book.objects.defer("title").get(title="Emma").pages == 474
    assert len(fast_statements()) == 3, "other fields are other SQL"


@pytest.mark.usefixtures("library")
def test_answers_and_writes_ignore_deferred_fields_like_django() -> None:
    long_books = Book.objects.only("title").filter(pages__gt=300)
    assert long_books.count() == 2
    assert long_books.exists()
    assert sorted(long_books.values_list("pages", flat=True)) == [412, 474]
    assert long_books.update(pages=1) == 2


@pytest.mark.usefixtures("library")
def test_prefetching_with_only() -> None:

    def books_by_author() -> list[tuple[str, list[set[str]], list[str]]]:
        books = Book.objects.only("title", "author").order_by("title")
        found = []
        for author in Author.objects.only("name").prefetch_related(Prefetch("books", queryset=books)):
            deferred = [book.get_deferred_fields() for book in author.books.all()]
            found.append((author.name, deferred, [book.title for book in author.books.all()]))
        return found

    expected = djangos(books_by_author)
    with CaptureQueriesContext(connection) as captured:
        assert books_by_author() == expected
    assert len(captured.captured_queries) == 2, "the authors, then all their books at once"


@pytest.mark.usefixtures("library")
def test_errors_are_djangos_and_come_when_django_raises_them() -> None:
    books: Any = Book.objects  # `Any`: wrong calls, on purpose
    with pytest.raises(TypeError, match=r"Cannot pass None as an argument to only\(\)"):
        books.only(None)
    with pytest.raises(TypeError, match=r"Cannot call only\(\) after \.values\(\)"):
        books.values("title").only("title")
    with pytest.raises(TypeError, match=r"Cannot call defer\(\) after \.values\(\)"):
        books.values_list("title").defer("title")
    # Django looks the names up only when it writes the SQL.
    wrong_name = books.only("no_such_field")
    with pytest.raises(FieldDoesNotExist, match="Book has no field named 'no_such_field'"):
        list(wrong_name)
    deferred_and_joined = books.select_related("author").defer("author")
    with pytest.raises(FieldError, match=r"Field Book\.author cannot be both deferred and traversed"):
        list(deferred_and_joined)
