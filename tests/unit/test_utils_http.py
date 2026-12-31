"""`djox.utils.http` answers exactly like Django.

Django's own tests for these functions run in `tests/django_suite/utils_tests`.
Here both versions get the same generated values, right and wrong ones, and
must give the same answer or raise the same exception.
"""

import array
import datetime
import decimal
import random
from collections.abc import Callable
from typing import Any

import pytest
from django.utils import http as django_http
from django.utils.functional import lazystr

from djox.utils import http

# Characters that Python's text methods and regular expressions treat in special
# ways: spaces only Python strips, digits and letters of other scripts, letters
# that change under `lower()`, and a half character (surrogate).
ODD = [
    "\n",
    "\t",
    " ",
    "\x00",
    "\x1c",
    "\x85",
    "\xa0",
    "\u2028",
    "é",
    "ß",
    "İ",
    "Σ",
    "K",
    "\u0661",
    "\uff11",
    "½",
    "\u0345",
]
ODD += ["中", "😀", "\U00016d70", "\ua7cb"]


def outcome(function: Callable[..., Any], *values: Any) -> Any:
    """What `function` answers, or the class of the exception it raises."""
    try:
        return function(*values)
    except Exception as error:
        return type(error)


def assert_same(name: str, *values: Any) -> Any:
    expected = outcome(getattr(django_http, name), *values)
    assert outcome(getattr(http, name), *values) == expected, (name, values)
    return expected


def mixed_text(generator: random.Random, pieces: list[str], longest: int = 8) -> str:
    return "".join(generator.choice(pieces) for _ in range(generator.randint(0, longest)))


def test_http_date_writes_times_like_django() -> None:
    generator = random.Random(1)
    for size in [10, 10**6, 10**10, 3 * 10**11]:
        for _ in range(3_000):
            assert_same("http_date", generator.randint(-size, size))
            assert_same("http_date", generator.uniform(-size, size))
    # Rounding to microseconds, and the edges of the years 1 to 9999.
    edges = [0.9999999, -0.0000005, -0.5, 1.0000005, -62_135_596_800, -62_135_596_801, 253_402_300_799]
    edges += [253_402_300_799.9999999, 253_402_300_800, 10**18, 10**30, float("nan"), float("inf")]
    for value in [*edges, True, "1", decimal.Decimal(1), b"1", [1]]:
        assert_same("http_date", value)


def test_http_date_without_a_time_is_now() -> None:
    before = django_http.parse_http_date(django_http.http_date())
    now = http.parse_http_date(http.http_date())
    assert before <= now <= before + 2


def random_date_text(generator: random.Random) -> str:
    """One of the three formats, sometimes with a wrong piece."""

    def piece(right: str, wrong: list[str]) -> str:
        return generator.choice(wrong) if generator.random() < 0.04 else right

    def two_digits(highest: int) -> str:
        number = f"{generator.randint(0, highest):02d}"
        return piece(number, ["1", "001", "١٢", " 1", "ab"])

    weekday = piece("Sun", ["Su", "中中中", "a_1", "a b", "\u0345ab", "\U00016d70ab", "-un"])
    month = piece(
        generator.choice(["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec", "nOV"]),
        ["Foo", "İan"],
    )
    day = two_digits(32)
    year = f"{generator.choice([0, 1, 37, 69, 94, 1969, 1994, 2000, 2024, 9999]):04d}"
    clock = f"{two_digits(24)}{piece(':', ['.'])}{two_digits(60)}:{two_digits(60)}"
    space = piece(" ", ["", "  ", "\t"])
    end = piece(generator.choice(["", "\n"]), [" ", "\n\n", "\ud800"])
    shape = generator.randrange(3)
    if shape == 0:
        return f"{weekday},{space}{day} {month} {year} {clock} GMT{end}"
    if shape == 1:
        long_weekday = piece("Sunday", ["Sun", "Wednesdayx", "éééééé", weekday])
        return f"{long_weekday}, {day}-{month}-{year[2:]}{space}{clock} GMT{end}"
    short_day = piece(generator.choice([day, f" {generator.randint(0, 9)}"]), ["9"])
    return f"{weekday} {month}{space}{short_day} {clock} {year}{end}"


@pytest.mark.parametrize("name", ["parse_http_date", "parse_http_date_safe"])
def test_dates_are_read_like_django(name: str) -> None:
    generator = random.Random(2)
    dates_read = 0
    for _ in range(20_000):
        dates_read += isinstance(assert_same(name, random_date_text(generator)), int)
    assert dates_read > 5_000  # the mix isn't only nonsense
    for value in ["", None, 5, b"Sun Nov  6 08:49:37 1994", ["x"], lazystr("Sun Nov  6 08:49:37 1994")]:
        assert_same(name, value)


def test_a_wrong_date_has_django_message() -> None:
    for text in ["it's\n'no' date", "Sun, 31 Feb 1994 08:49:37 GMT"]:
        with pytest.raises(ValueError, match="date") as expected:
            django_http.parse_http_date(text)
        with pytest.raises(ValueError, match="date") as error:
            http.parse_http_date(text)
        assert str(error.value) == str(expected.value)


def test_base36_to_int_reads_texts_like_django() -> None:
    generator = random.Random(3)
    pieces = [*"0123456789azAZ_+- #.", *ODD, "\ud800"]
    for _ in range(30_000):
        text = mixed_text(generator, pieces, longest=15)
        assert_same("base36_to_int", text)
        assert_same("base36_to_int", text.encode(errors="replace"))
    for value in ["z" * 13, "1" * 14, 123, 3.1, None, {1: 2}, (1, 2, 3), bytearray(b"z"), lazystr("z")]:
        assert_same("base36_to_int", value)


def test_int_to_base36_writes_numbers_like_django() -> None:
    generator = random.Random(4)
    for bits in [4, 32, 64, 127, 129, 600]:
        for _ in range(1_000):
            assert_same("int_to_base36", generator.getrandbits(bits))
    values = [-1, -(10**50), 0, 35, 36, 2**128 - 1, 2**128, True, False, -1.0, 3.1, 100.0, float("nan"), float("inf")]
    for value in [*values, "1", None, {1: 2}, (1,), decimal.Decimal(5), b"1"]:
        assert_same("int_to_base36", value)


def test_urlsafe_base64_encode_is_django() -> None:
    generator = random.Random(5)
    for _ in range(3_000):
        data = generator.randbytes(generator.randint(0, 40))
        assert_same("urlsafe_base64_encode", data)
    odd_values: list[Any] = [bytearray(b"ab"), memoryview(b"abcd")[::2], array.array("i", [1, 2]), "ab", None, 5]
    for value in odd_values:
        assert_same("urlsafe_base64_encode", value)


def test_urlsafe_base64_decode_is_django() -> None:
    generator = random.Random(6)
    pieces = [*"ABCxyz019-_+/", *"ABCxyz019-_", *"== .\n!", "é", "\ud800"]
    for _ in range(30_000):
        assert_same("urlsafe_base64_decode", mixed_text(generator, pieces, longest=14))
    for _ in range(3_000):
        encoded = django_http.urlsafe_base64_encode(generator.randbytes(generator.randint(0, 40)))
        assert_same("urlsafe_base64_decode", encoded)
    for value in [b"YWI", None, 5, bytearray(b"YWI"), lazystr("YWI")]:
        assert_same("urlsafe_base64_decode", value)


def test_etags_are_read_and_quoted_like_django() -> None:
    generator = random.Random(7)
    pieces = ['"', '"', "W/", "w/", ",", ", ", "*", "a", "\\", *ODD]
    for _ in range(30_000):
        text = mixed_text(generator, pieces)
        assert_same("parse_etags", text)
        assert_same("quote_etag", text)
    for value in [None, 5, b"a", b"*", bytearray(b"a")]:
        assert_same("parse_etags", value)
        assert_same("quote_etag", value)


def test_is_same_domain_is_django() -> None:
    generator = random.Random(8)
    pieces = [
        "a",
        "A",
        "b",
        ".",
        ".",
        ":8",
        "com",
        "\u03a3",
        "\u03c3",
        "\u03c2",
        "İ",
        "i̇",
        "ß",
        "\ua7cb",
        "\u0264",
        "\ud800",
    ]
    matches = 0
    for _ in range(50_000):
        pattern = mixed_text(generator, pieces, longest=4)
        host = generator.choice(["", "a", "b."]) + generator.choice([pattern, pattern.lower(), pattern[1:], "com"])
        matches += assert_same("is_same_domain", host, pattern) is True
    assert matches > 5_000
    values: list[Any] = [None, "", ".a", "a", b"a", b".a", b"", 5, lazystr(".a"), lazystr("a")]
    for host in values:
        for pattern in values:
            assert_same("is_same_domain", host, pattern)


def test_leading_slashes_are_escaped_like_django() -> None:
    generator = random.Random(9)
    for _ in range(5_000):
        assert_same("escape_leading_slashes", mixed_text(generator, ["/", "/", "\\", "a", "%2F", *ODD]))
    for value in [None, 5, b"//a", bytearray(b"a")]:
        assert_same("escape_leading_slashes", value)


def test_content_disposition_header_is_django() -> None:
    generator = random.Random(10)
    pieces = ["a", " ", '"', "\\", "/", "~", "_", ".", "-", "%", "'", ";", "\t", "\n", "\r", "\x7f", *ODD, "\ud800"]
    for _ in range(30_000):
        assert_same("content_disposition_header", generator.choice([True, False]), mixed_text(generator, pieces))
    for filename in [None, "", 0, b"", b"a", 5, ["a"], lazystr("a")]:
        for as_attachment in [True, False, None, "yes"]:
            assert_same("content_disposition_header", as_attachment, filename)


def test_arguments_can_be_passed_by_django_names() -> None:
    assert http.http_date(epoch_seconds=0) == "Thu, 01 Jan 1970 00:00:00 GMT"
    assert http.base36_to_int(s="16") == 42
    assert http.int_to_base36(i=42) == "16"
    assert http.parse_etags(etag_str="*") == ["*"]
    assert http.content_disposition_header(as_attachment=True, filename=None) == "attachment"


def test_a_frozen_clock_freezes_http_date(monkeypatch: pytest.MonkeyPatch) -> None:
    monkeypatch.setattr("time.time", lambda: datetime.datetime(2007, 1, 1, tzinfo=datetime.UTC).timestamp())
    assert http.http_date() == django_http.http_date() == "Mon, 01 Jan 2007 00:00:00 GMT"
