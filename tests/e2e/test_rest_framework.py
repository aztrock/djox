"""`djox.rest_framework`: DRF serializers that read faster, with the same results.

Each test writes its serializers once, as a function of the module they come
from, and builds them twice: with DRF's own classes and with djox's. The two
must give exactly the same data: keys, their order, values and their types,
and the same errors.
"""

import datetime
import decimal
import enum
import gc
import random
import sys
import uuid
import weakref
import zoneinfo
from collections.abc import Callable, Iterator
from contextlib import contextmanager
from types import FrameType, SimpleNamespace
from typing import Any

import pytest
from django.db import connection
from django.test.utils import CaptureQueriesContext, override_settings
from django.utils import timezone
from django.utils.safestring import mark_safe
from rest_framework import fields, serializers
from rest_framework.utils.serializer_helpers import ReturnDict, ReturnList

import djox.rest_framework
from djox.rest_framework import _plan
from tests.e2e.kinds.models import EveryKind
from tests.e2e.library.models import Author, Biography, Book, Edition, Publisher

pytestmark = pytest.mark.django_db

# A function that builds the serializer under test from `rest_framework.serializers`
# or from `djox.rest_framework`: both have `Serializer` and `ModelSerializer`.
Build = Callable[[Any], Any]


def assert_identical(fast: object, slow: object, path: str = "data") -> None:
    """Equal, of the same types, with dict keys in the same order (`1 == True` isn't enough)."""
    assert type(fast) is type(slow), f"{path}: {fast!r} and {slow!r}"
    if isinstance(fast, dict) and isinstance(slow, dict):
        assert list(fast) == list(slow), path
        for key in fast:
            assert_identical(fast[key], slow[key], f"{path}[{key!r}]")
    elif isinstance(fast, list) and isinstance(slow, list):
        assert len(fast) == len(slow), path
        for index, (one, other) in enumerate(zip(fast, slow, strict=True)):
            assert_identical(one, other, f"{path}[{index}]")
    elif isinstance(fast, decimal.Decimal):
        assert str(fast) == str(slow), path  # `1.0 == 1.00`, but they print differently
    else:
        assert fast == slow, f"{path}: {fast!r} and {slow!r}"


@contextmanager
def a_plan_for_every_object() -> Iterator[None]:
    """Rust represents every object in the block, also when there are too few to be worth a plan."""
    with pytest.MonkeyPatch.context() as patch:
        patch.setattr(_plan, "FEWEST_OBJECTS_FOR_A_PLAN", 1)
        yield


def compare(build: Build, instance: Any, **options: Any) -> Any:
    """The data of djox's serializer, checked against DRF's: as users get it, and with Rust from the first object."""
    slow = build(serializers)(instance, **options).data
    assert_identical(build(djox.rest_framework)(instance, **options).data, slow)
    with a_plan_for_every_object():
        fast = build(djox.rest_framework)(instance, **options).data
    assert_identical(fast, slow)
    return fast


def error_of(build: Build, instance: Any) -> tuple[type, str]:
    """The exception `.data` raises: its class and message."""
    with pytest.raises(Exception) as raised:  # noqa: PT011  (any error: it is compared with DRF's)
        _ = build(serializers)(instance).data
    slow = (type(raised.value), str(raised.value))
    with pytest.raises(Exception) as raised:  # noqa: PT011
        _ = build(djox.rest_framework)(instance).data
    assert (type(raised.value), str(raised.value)) == slow
    with a_plan_for_every_object(), pytest.raises(Exception) as raised:  # noqa: PT011
        _ = build(djox.rest_framework)(instance).data
    assert (type(raised.value), str(raised.value)) == slow
    return slow


# The serializers most projects write.


def book_serializer(base: Any) -> Any:
    class AuthorSerializer(base.ModelSerializer):  # type: ignore[misc]  # `base` is a module
        class Meta:
            model = Author
            fields = ("id", "name")

    class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
        author = AuthorSerializer()

        class Meta:
            model = Book
            fields = ("id", "title", "pages", "price", "published", "in_print", "author")

    return BookSerializer


def make_books(count: int = 3) -> list[Book]:
    author = Author.objects.create(name="Frank Herbert")
    for number in range(count):
        Book.objects.create(
            title=f"Dune {number}",
            pages=400 + number,
            price=decimal.Decimal("9.9"),
            published=datetime.datetime(1965, 8, 1, 12, 30, number, tzinfo=datetime.UTC),
            author=author,
        )
    return list(Book.objects.select_related("author").order_by("id"))


def test_a_model_serializer_with_a_nested_serializer() -> None:
    book = make_books(1)[0]

    data = djox_data(book_serializer, book)

    assert data == {
        "id": book.pk,
        "title": "Dune 0",
        "pages": 400,
        "price": "9.90",
        "published": "1965-08-01T12:30:00Z",
        "in_print": True,
        "author": {"id": book.author.pk, "name": "Frank Herbert"},
    }
    compare(book_serializer, book)


def djox_data(build: Build, instance: Any, **options: Any) -> Any:
    with a_plan_for_every_object():
        return build(djox.rest_framework)(instance, **options).data


def test_many_objects_and_a_queryset() -> None:
    books = make_books()

    data = compare(book_serializer, books, many=True)

    assert [book["title"] for book in data] == ["Dune 0", "Dune 1", "Dune 2"]
    compare(book_serializer, Book.objects.order_by("id"), many=True)
    compare(book_serializer, [], many=True)


def test_data_keeps_drfs_types_and_the_link_to_the_serializer() -> None:
    books = make_books()
    serializer = book_serializer(djox.rest_framework)(books, many=True)

    data = serializer.data

    assert type(data) is ReturnList
    assert type(data.serializer) is djox.rest_framework.ListSerializer
    one = book_serializer(djox.rest_framework)(books[0])
    assert type(one.data) is ReturnDict
    assert one.data.serializer is one


def test_no_query_is_made_that_drf_does_not_make() -> None:
    make_books()

    def build(base: Any) -> Any:
        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Book
                fields = ("title", "author")  # a primary key: no query for the author

        return BookSerializer

    for queryset in [Book.objects.order_by("id"), Book.objects.only("title").order_by("id")]:
        for serializer_builder in [build, book_serializer]:
            with CaptureQueriesContext(connection) as slow:
                _ = serializer_builder(serializers)(queryset.all(), many=True).data
            with CaptureQueriesContext(connection) as fast:
                _ = serializer_builder(djox.rest_framework)(queryset.all(), many=True).data
            assert [query["sql"] for query in fast] == [query["sql"] for query in slow]


def test_python_field_methods_are_not_called_for_plain_fields() -> None:
    books = make_books()
    serializer = book_serializer(djox.rest_framework)(books, many=True)

    with python_calls_in_drf_fields() as called:
        _ = serializer.data

    assert "get_attribute" not in called
    assert "to_representation" not in called


# Few objects: a plan costs more than it saves.


@pytest.fixture
def plans_made(monkeypatch: pytest.MonkeyPatch) -> list[Any]:
    """The serializers that got a plan during the test."""
    serializers_with_a_plan = []
    make_plan = _plan.make_plan

    def note(serializer: Any, readable_fields: list[Any]) -> Any:
        serializers_with_a_plan.append(serializer)
        return make_plan(serializer, readable_fields)

    monkeypatch.setattr(_plan, "make_plan", note)
    return serializers_with_a_plan


def test_an_empty_list_does_not_even_build_the_fields(plans_made: list[Any]) -> None:
    serializer = book_serializer(djox.rest_framework)([], many=True)

    assert serializer.data == []

    assert plans_made == []
    assert "fields" not in serializer.child.__dict__  # DRF builds them when first asked


def test_a_plan_is_made_only_for_enough_objects(plans_made: list[Any]) -> None:
    books = make_books()
    serializer_class = book_serializer(djox.rest_framework)

    _ = serializer_class(books[0]).data
    _ = serializer_class(books[:2], many=True).data
    assert plans_made == []

    _ = serializer_class(books, many=True).data
    assert len(plans_made) == 2  # the book's and the nested author's


def test_a_serializer_built_for_each_object(plans_made: list[Any]) -> None:
    """The case where djox was slower than DRF: `Child(..., many=True)` inside a method field."""
    books = make_books()

    def build(base: Any) -> Any:
        class AuthorSerializer(base.ModelSerializer):  # type: ignore[misc]
            books = serializers.SerializerMethodField()

            class Meta:
                model = Author
                fields = ("name", "books")

            def get_books(self, author: Author) -> Any:
                return book_serializer(base)(author.books.all()[: author.shown], many=True).data  # type: ignore[attr-defined]

        return AuthorSerializer

    authors = []
    for shown in range(4):
        author = Author.objects.get(pk=books[0].author.pk)
        author.shown = shown  # type: ignore[attr-defined]
        authors.append(author)

    serializer = build(djox.rest_framework)(authors, many=True)
    _ = serializer.data

    # The authors' own plan, then the last author's three books and their author.
    assert len(plans_made) == 3
    compare(build, authors, many=True)


def test_one_serializer_called_many_times_gets_its_plan(plans_made: list[Any]) -> None:
    """A `to_representation()` of yours calls djox's for one object at a time."""
    books = make_books()
    serializer = book_serializer(djox.rest_framework)()

    results = [serializer.to_representation(book) for book in books]

    assert plans_made[0] is serializer
    assert results == book_serializer(serializers)(books, many=True).data


def test_empty_nested_lists_do_not_build_their_fields() -> None:
    authors = [Author.objects.create(name=str(number)) for number in range(3)]

    class AuthorSerializer(djox.rest_framework.ModelSerializer[Author]):
        books = book_serializer(djox.rest_framework)(many=True)

        class Meta:
            model = Author
            fields = ("name", "books")

    serializer: Any = AuthorSerializer(authors, many=True)

    assert [author["books"] for author in serializer.data] == [[], [], []]

    assert "fields" not in serializer.child.fields["books"].child.__dict__


def test_a_generator_is_read_as_it_goes() -> None:
    """A `queryset.iterator()` never has all its objects in memory, whatever the size."""
    alive: weakref.WeakSet[Any] = weakref.WeakSet()
    most_alive = 0

    class Thing:
        name = "thing"

    def things() -> Iterator[Thing]:
        nonlocal most_alive
        for _ in range(50):
            thing = Thing()
            alive.add(thing)
            most_alive = max(most_alive, len(alive))
            yield thing

    class Things(djox.rest_framework.Serializer):
        name = fields.CharField()

    assert len(Things(things(), many=True).data) == 50
    assert most_alive < 10


@contextmanager
def python_calls_in_drf_fields() -> Iterator[list[str]]:
    """The names of the functions of DRF's fields that run in the block."""
    names: list[str] = []

    def note(frame: FrameType, event: str, argument: object) -> None:
        if event == "call" and frame.f_code.co_filename in (fields.__file__, serializers.__file__):
            names.append(frame.f_code.co_name)

    previous = sys.getprofile()
    sys.setprofile(note)
    try:
        yield names
    finally:
        sys.setprofile(previous)


def test_the_serializer_and_its_objects_are_freed() -> None:
    serializer = book_serializer(djox.rest_framework)(make_books(1)[0])
    with a_plan_for_every_object():
        assert serializer.data  # not kept: the data links back to its serializer
    gone = weakref.ref(serializer)

    del serializer
    gc.collect()

    assert gone() is None


# Every kind of field.


def every_kind_serializer(base: Any) -> Any:
    class EveryKindSerializer(base.ModelSerializer):  # type: ignore[misc]
        class Meta:
            model = EveryKind
            fields = "__all__"

    return EveryKindSerializer


FULL = {
    "boolean": True,
    "integer": -7,
    "big_integer": 2**40,
    "floating": 0.1,
    "decimal": decimal.Decimal("12.34"),
    "char": "Dune",
    "text": "ünïcode ✓",
    "date": datetime.date(2024, 5, 1),
    "time": datetime.time(9, 30, 0, 250000),
    "moment": datetime.datetime(2024, 5, 1, 9, 30, 15, 123456, tzinfo=datetime.UTC),
    "duration": datetime.timedelta(days=2, seconds=3, microseconds=5),
    "uuid": uuid.UUID("a8098c1a-f86e-11da-bd1a-00112444be1e"),
    "binary": b"\x00\xff",
    "json": {"a": [1, 2.5, None], "b": "c"},
    "ip_address": "192.0.2.1",
}


def test_every_kind_of_model_field() -> None:
    saved = EveryKind.objects.create(**FULL)

    compare(every_kind_serializer, saved)
    compare(every_kind_serializer, EveryKind.objects.get(pk=saved.pk))


def test_every_kind_of_model_field_when_empty() -> None:
    saved = EveryKind.objects.create()

    data = compare(every_kind_serializer, saved)

    assert data["decimal"] is None
    assert data["moment"] is None


@pytest.mark.parametrize("seed", range(5))
def test_random_values(seed: int) -> None:
    rng = random.Random(seed)
    zones = [datetime.UTC, zoneinfo.ZoneInfo("America/Bogota"), zoneinfo.ZoneInfo("Asia/Kolkata")]
    objects = []
    for _ in range(40):
        moment = datetime.datetime(2000, 1, 1, tzinfo=rng.choice(zones)) + datetime.timedelta(
            seconds=rng.randrange(10**9), microseconds=rng.choice([0, 1, 999999])
        )
        text = "".join(rng.choice("aé✓ \n'\"\\0") for _ in range(rng.randrange(8)))
        values: dict[str, Any] = {
            "boolean": rng.choice([True, False, 1, 0, "true", "no"]),
            "integer": rng.choice([0, rng.randrange(-(10**9), 10**9), True, "12"]),
            "big_integer": rng.randrange(-(2**62), 2**62),
            "floating": rng.choice([rng.uniform(-1e18, 1e18), 0.0, -0.0, 3, decimal.Decimal("1.5")]),
            "decimal": rng.choice(
                [
                    decimal.Decimal(rng.randrange(-(10**7), 10**7)).scaleb(-rng.randrange(0, 7)),
                    decimal.Decimal("-0.00001"),
                    decimal.Decimal("1E+3"),
                    7,
                    2.675,
                    "3.14159",
                ]
            ),
            "char": rng.choice([text, mark_safe(text), 42, Color.RED]),
            "date": moment.date(),
            "time": moment.timetz().replace(tzinfo=None),
            "moment": rng.choice([moment, moment.replace(tzinfo=None), "as written"]),
            "uuid": uuid.UUID(int=rng.getrandbits(128)),
        }
        for name in values:
            if rng.random() < 0.15:
                values[name] = None
        objects.append(EveryKind(**values))  # not saved: DRF only reads attributes

    with override_settings(TIME_ZONE="Europe/Madrid"):
        for instance in objects:
            compare(every_kind_serializer, instance)


class Color(enum.StrEnum):
    RED = "red"


@pytest.mark.parametrize(
    "drf_settings",
    [
        {"COERCE_DECIMAL_TO_STRING": False},
        {"DATETIME_FORMAT": "%d/%m/%Y %H:%M", "DATE_FORMAT": "%d/%m", "TIME_FORMAT": "%H"},
        {"DATETIME_FORMAT": None, "DATE_FORMAT": None, "TIME_FORMAT": None},
        {"COERCE_BIGINT_TO_STRING": True},
        {"UUID_FORMAT": "int"},
    ],
)
def test_drf_settings(drf_settings: dict[str, Any]) -> None:
    saved = EveryKind.objects.create(**FULL)

    with override_settings(REST_FRAMEWORK=drf_settings):
        compare(every_kind_serializer, saved)


def test_settings_changed_between_two_uses_of_one_serializer() -> None:
    saved = EveryKind.objects.create(**FULL)
    serializer = every_kind_serializer(djox.rest_framework)()
    with a_plan_for_every_object():
        assert serializer.to_representation(saved)["decimal"] == "12.3400"

    with a_plan_for_every_object(), override_settings(REST_FRAMEWORK={"COERCE_DECIMAL_TO_STRING": False}):
        assert serializer.to_representation(saved)["decimal"] == decimal.Decimal("12.3400")


def test_datetimes_are_written_in_the_active_time_zone() -> None:
    saved = EveryKind.objects.create(**FULL)

    with timezone.override(zoneinfo.ZoneInfo("America/Bogota")):
        data = compare(every_kind_serializer, saved)

    assert data["moment"] == "2024-05-01T04:30:15.123456-05:00"
    with override_settings(USE_TZ=False):
        compare(every_kind_serializer, saved)


def test_field_options() -> None:
    saved = EveryKind.objects.create(**FULL)

    def build(base: Any) -> Any:
        class Options(base.Serializer):  # type: ignore[misc]
            as_number = fields.DecimalField(
                max_digits=12, decimal_places=2, coerce_to_string=False, source="decimal", rounding=decimal.ROUND_DOWN
            )
            localized = fields.DecimalField(max_digits=12, decimal_places=4, localize=True, source="decimal")
            any_places = fields.DecimalField(max_digits=None, decimal_places=None, source="decimal")
            too_big = fields.DecimalField(max_digits=None, decimal_places=1, source="floating")
            in_tokyo = fields.DateTimeField(default_timezone=zoneinfo.ZoneInfo("Asia/Tokyo"), source="moment")
            day_only = fields.DateTimeField(format="%Y-%m-%d", source="moment")
            choice = fields.ChoiceField(choices=[("Dune", "Dune"), ("", "none")], source="char")
            number_choice = fields.ChoiceField(choices=[(-7, "minus seven")], source="integer")
            unknown_choice = fields.ChoiceField(choices=["other"], source="char")
            email = fields.EmailField(source="char")
            slug = fields.SlugField(source="char")
            url = fields.URLField(source="char")
            regex = fields.RegexField("a", source="char")
            address = fields.IPAddressField(source="ip_address")
            read_only = fields.ReadOnlyField(source="json")
            number_as_text = fields.CharField(source="integer")
            text_as_boolean = fields.BooleanField(source="char")
            nothing = fields.BooleanField(source="text", allow_null=True)
            identifier = fields.UUIDField(source="uuid", format="hex")
            hidden = fields.CharField(write_only=True)

        return Options

    compare(build, saved)
    saved.char = ""
    saved.text = "null"
    compare(build, saved)


def test_an_error_from_a_value_is_drfs_error() -> None:
    def build(base: Any) -> Any:
        class Numbers(base.Serializer):  # type: ignore[misc]
            number = fields.IntegerField()

        return Numbers

    error_of(build, SimpleNamespace(number="many"))
    error_of(every_kind_serializer, EveryKind(decimal=decimal.Decimal("123456789.5")))  # too many digits
    error_of(every_kind_serializer, EveryKind(date=datetime.datetime(2020, 1, 1)))


def tree_serializer(base: Any) -> Any:
    class NodeSerializer(base.Serializer):  # type: ignore[misc]
        number = fields.IntegerField()

        def get_fields(self) -> Any:
            declared = super().get_fields()
            declared["children"] = NodeSerializer(many=True)  # a serializer that nests itself
            return declared

    return NodeSerializer


def test_a_serializer_that_nests_itself() -> None:
    node: dict[str, Any] = {"number": 0, "children": []}
    for number in range(1, 120):
        node = {"number": number, "children": [node]}

    compare(tree_serializer, node)


def test_data_that_contains_itself_is_a_recursion_error() -> None:
    node: dict[str, Any] = {"number": 0, "children": []}
    node["children"].append(node)

    with pytest.raises(RecursionError):
        _ = tree_serializer(djox.rest_framework)(node).data
    with a_plan_for_every_object(), pytest.raises(RecursionError):
        _ = tree_serializer(djox.rest_framework)(node).data


# Sources.


def test_dotted_sources_and_nulls_on_the_way() -> None:
    books = make_books(2)
    publisher = Publisher.objects.create(name="Chilton")
    Edition.objects.create(book=books[0], publisher=publisher, number=1)
    Edition.objects.create(book=books[1], publisher=None, number=2)

    def build(base: Any) -> Any:
        class EditionSerializer(base.ModelSerializer):  # type: ignore[misc]
            author_name = fields.CharField(source="book.author.name")
            publisher_name = fields.CharField(source="publisher.name", allow_null=True)
            publisher_or_skip = fields.CharField(source="publisher.name", required=False)
            publisher_or_default = fields.CharField(source="publisher.name", default="self")
            publisher_key: Any = serializers.PrimaryKeyRelatedField(source="publisher", read_only=True)

            class Meta:
                model = Edition
                fields = (
                    "author_name",
                    "publisher_name",
                    "publisher_or_skip",
                    "publisher_or_default",
                    "publisher_key",
                    "publisher",
                    "book",
                )

        return EditionSerializer

    data = compare(build, Edition.objects.order_by("number"), many=True)

    assert data[1]["publisher_name"] is None
    assert "publisher_or_skip" not in data[1]
    assert data[1]["publisher_or_default"] == "self"
    assert data[1]["publisher"] is None


def test_a_related_object_that_does_not_exist() -> None:
    with_biography = Author.objects.create(name="Ann")
    Biography.objects.create(author=with_biography, text="Born.")
    without = Author.objects.create(name="Bo")

    def build(base: Any) -> Any:
        class BiographySerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Biography
                fields = ("text", "author")

        class AuthorSerializer(base.ModelSerializer):  # type: ignore[misc]
            biography = BiographySerializer()
            words = fields.CharField(source="biography.text")

            class Meta:
                model = Author
                fields = ("name", "biography", "words")

        return AuthorSerializer

    data = compare(build, [with_biography, without], many=True)

    assert data[1] == {"name": "Bo", "biography": None, "words": None}


def test_many_related_objects() -> None:
    books = make_books()

    def build(base: Any) -> Any:
        class AuthorSerializer(base.ModelSerializer):  # type: ignore[misc]
            books = book_serializer(base)(many=True)
            book_keys: Any = serializers.PrimaryKeyRelatedField(source="books", many=True, read_only=True)

            class Meta:
                model = Author
                fields = ("name", "books", "book_keys")

        return AuthorSerializer

    compare(build, books[0].author)
    compare(build, Author.objects.prefetch_related("books"), many=True)
    error_of(build, Author(name="not saved"))  # its related managers can't be read


def test_missing_and_callable_sources() -> None:
    class Thing:
        name = "thing"
        nothing = None

        @property
        def shouting(self) -> str:
            return self.name.upper()

        def greeting(self) -> str:
            return "hello"

        @property
        def broken(self) -> str:
            raise AttributeError("no such thing inside")

    def build(base: Any) -> Any:
        class Things(base.Serializer):  # type: ignore[misc]
            name = fields.CharField()
            shouting = fields.CharField()
            greeting = fields.CharField()
            missing = fields.CharField(required=False)
            fallback = fields.CharField(source="nothing.name", default="none")
            whole = fields.ReadOnlyField(source="*")

        return Things

    data = compare(build, Thing())

    assert data["greeting"] == "hello"
    assert "missing" not in data


@pytest.mark.parametrize("source", ["missing", "broken", "nothing.name", "upper_text.upper"])
def test_errors_about_a_source_are_drfs_errors(source: str) -> None:
    class Thing:
        nothing = None
        upper_text = "text"

        @property
        def broken(self) -> str:
            raise AttributeError("no such thing inside")

    def build(base: Any) -> Any:
        class Things(base.Serializer):  # type: ignore[misc]
            value = fields.CharField(source=source)

        return Things

    error_of(build, Thing())


def test_dictionaries_and_primitive_objects() -> None:
    def build(base: Any) -> Any:
        class Inner(base.Serializer):  # type: ignore[misc]
            size = fields.IntegerField()

        class Outer(base.Serializer):  # type: ignore[misc]
            name = fields.CharField()
            ratio = fields.FloatField()
            box = Inner()
            boxes = Inner(many=True)
            deep = fields.IntegerField(source="box.size")

        return Outer

    value = {"name": "a", "ratio": 2, "box": {"size": "3"}, "boxes": [{"size": 1}, SimpleNamespace(size=2.9)]}

    compare(build, value)
    compare(build, [value, SimpleNamespace(**value)], many=True)
    error_of(build, {"name": "a"})


# Code of your own.


def test_method_fields_and_custom_fields() -> None:
    books = make_books()

    class Shout(fields.CharField):
        def to_representation(self, value: Any) -> str:
            return str(value).upper()

    def build(base: Any) -> Any:
        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            loud = Shout(source="title")
            summary = serializers.SerializerMethodField()
            text: Any = serializers.StringRelatedField(source="author")

            class Meta:
                model = Book
                fields = ("loud", "summary", "pages", "text")

            def get_summary(self, book: Book) -> str:
                return f"{book.title} ({book.pages})"

        return BookSerializer

    data = compare(build, books, many=True)

    assert data[0]["loud"] == "DUNE 0"
    assert data[0]["summary"] == "Dune 0 (400)"


def test_overridden_methods_are_called() -> None:
    books = make_books()

    def build(base: Any) -> Any:
        class AuthorSerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Author
                fields = ("name",)

            def to_representation(self, author: Author) -> Any:
                data = super().to_representation(author)
                data["upper"] = author.name.upper()
                return data

        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            author = AuthorSerializer()

            class Meta:
                model = Book
                fields = ("title", "pages", "author")

            def get_fields(self) -> Any:
                declared = super().get_fields()
                # Methods replaced on one field object.
                declared["title"].to_representation = lambda value: f"<{value}>"
                declared["pages"].get_attribute = lambda book: book.pages * 2
                return declared

            def to_representation(self, book: Book) -> Any:
                data = super().to_representation(book)
                data["extra"] = True
                return data

        return BookSerializer

    compare(build, books[0])
    data = compare(build, books, many=True)

    assert data[0] == {
        "title": "<Dune 0>",
        "pages": 800,
        "author": {"name": "Frank Herbert", "upper": "FRANK HERBERT"},
        "extra": True,
    }


def test_fields_that_change_from_one_object_to_the_next() -> None:
    books = make_books()

    def build(base: Any) -> Any:
        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Book
                fields = ("title", "pages")

            def to_representation(self, book: Book) -> Any:
                if book.pages > 400:
                    self.fields.pop("pages", None)
                return super().to_representation(book)

        return BookSerializer

    data = compare(build, books, many=True)

    assert list(data[0]) == ["title", "pages"]
    assert list(data[1]) == ["title"]


def test_a_method_overridden_for_a_whole_class_of_drf() -> None:
    books = make_books(1)
    original = fields.IntegerField.to_representation

    def roman(field: fields.IntegerField, value: int) -> str:
        return "CD"

    fields.IntegerField.to_representation = roman  # type: ignore[assignment,method-assign]  # a monkeypatch
    try:
        data = compare(book_serializer, books[0])
    finally:
        fields.IntegerField.to_representation = original  # type: ignore[method-assign]

    assert data["pages"] == "CD"


def test_deferred_fields_and_properties_behave_like_drf() -> None:
    make_books()

    compare(book_serializer, Book.objects.defer("title", "author").order_by("id"), many=True)
    compare(book_serializer, Book.objects.only("id").order_by("id"), many=True)


class OddBiography(Biography):
    """A model with its own `__getattribute__`, which djox must not skip."""

    class Meta:
        app_label = "library"
        proxy = True  # no table of its own

    def __getattribute__(self, name: str) -> Any:
        if name == "author_id":
            return 99
        return super().__getattribute__(name)


def test_a_primary_key_is_read_like_django_reads_it() -> None:
    def build(base: Any) -> Any:
        class BiographySerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = OddBiography
                fields = ("author",)

        return BiographySerializer

    data = compare(build, OddBiography(author_id=1))

    assert data == {"author": 99}


def test_a_list_serializer_class_of_your_own_stays() -> None:
    books = make_books()

    def build(base: Any) -> Any:
        class Counted(serializers.ListSerializer):  # type: ignore[type-arg]  # generic only in the stubs
            def to_representation(self, data: Any) -> Any:
                items = super().to_representation(data)
                return [{"total": len(items)}, *items]

        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Book
                fields = ("title",)
                list_serializer_class = Counted

        return BookSerializer

    data = compare(build, books, many=True)

    assert data[0] == {"total": 3}


def test_validation_and_saving_are_drfs() -> None:
    author = Author.objects.create(name="Ann")
    values = {"title": "New", "pages": "10", "price": "1.5", "published": "2020-01-01T00:00:00Z", "author": author.pk}

    def build(base: Any) -> Any:
        class BookSerializer(base.ModelSerializer):  # type: ignore[misc]
            class Meta:
                model = Book
                fields = ("title", "pages", "price", "published", "author")

        return BookSerializer

    serializer = build(djox.rest_framework)(data=values)
    assert serializer.is_valid(), serializer.errors
    book = serializer.save()

    assert book.pages == 10
    assert serializer.data == build(serializers)(book).data
