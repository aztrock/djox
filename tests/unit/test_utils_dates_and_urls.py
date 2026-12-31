"""`djox.utils.dateformat` and `encoding` answer exactly like Django.

Django's own tests for these functions run in `tests/django_suite/utils_tests`.
Here both versions get the same generated values, right and wrong ones, and
must give the same answer, of the same type, or raise the same exception.
"""

import random
from collections.abc import Callable
from datetime import UTC, date, datetime, time, timedelta, timezone, tzinfo
from pathlib import Path
from typing import Any
from zoneinfo import ZoneInfo

import pytest
from django.test import override_settings
from django.utils import dateformat as django_dateformat
from django.utils import encoding as django_encoding
from django.utils import translation
from django.utils.functional import Promise, lazystr
from django.utils.safestring import mark_safe
from django.utils.translation import gettext_lazy

from djox.utils import dateformat, encoding

FORMAT_PIECES = [*"aAbcdDeEfFgGhHiIjlLmMnNoOPrsStTUuwWyYzZ", *" :-/.,qx\\\\\néñ", "\ud800", r"\Y"]


def outcome(function: Callable[..., Any], *values: Any) -> Any:
    """What `function` answers and its type, or its exception."""
    try:
        answer = function(*values)
        if isinstance(answer, Promise):
            return "lazy", outcome(str, answer)
        return type(answer), answer
    except Exception as error:
        return "raised", type(error), str(error)


def assert_same(expected: Callable[..., Any], actual: Callable[..., Any], *values: Any) -> None:
    assert outcome(actual, *values) == outcome(expected, *values), (actual.__name__, values)


class OddTimeZone(tzinfo):
    """A zone of our own, with an offset that isn't a whole number of seconds."""

    def utcoffset(self, moment: datetime | None) -> timedelta:
        return timedelta(hours=1, microseconds=5)

    def tzname(self, moment: datetime | None) -> str:
        return "ODD"

    def dst(self, moment: datetime | None) -> timedelta:
        return timedelta()


class MyDateTime(datetime):
    pass


TIME_ZONES: list[tzinfo | None] = [
    None,
    None,
    UTC,
    timezone(timedelta(hours=-3, minutes=-30)),
    timezone(timedelta(seconds=1.5)),
    ZoneInfo("Europe/Copenhagen"),
    ZoneInfo("America/Santiago"),
    ZoneInfo("Australia/Lord_Howe"),
    OddTimeZone(),
]
# Around these, clocks jump forwards or back in the zones above.
CHANGES = [datetime(2015, 10, 25, 2, 30), datetime(2015, 3, 29, 2, 30), datetime(2024, 4, 7, 1, 45)]


def random_moment(generator: random.Random) -> Any:
    """A `datetime`, `date` or `time`, naive or aware."""
    moment = datetime.min + timedelta(microseconds=generator.randrange(315_537_897_600_000_000))
    if generator.random() < 0.3:
        moment = generator.choice(CHANGES) + timedelta(minutes=generator.randint(-90, 90))
    if generator.random() < 0.5:
        moment = moment.replace(microsecond=0)
    if generator.random() < 0.2:
        moment = moment.replace(minute=0, hour=generator.choice([0, 12]))
    moment = moment.replace(tzinfo=generator.choice(TIME_ZONES), fold=generator.randrange(2))
    kind = generator.randrange(10)
    if kind == 0:
        return moment.date()
    if kind == 1:
        return moment.timetz()
    if kind == 2 and generator.random() < 0.1:
        return MyDateTime.combine(moment.date(), moment.timetz())
    return moment


def random_format(generator: random.Random) -> Any:
    text = "".join(generator.choice(FORMAT_PIECES) for _ in range(generator.randint(0, 6)))
    return lazystr(text) if generator.random() < 0.05 else text


@pytest.mark.parametrize("language", ["en-us", "es", "pl", "ja"])
def test_dates_are_written_like_django(language: str) -> None:
    generator = random.Random(language)
    with translation.override(language), override_settings(TIME_ZONE="Europe/Copenhagen"):
        for _ in range(5_000):
            arguments = (random_moment(generator), random_format(generator))
            assert_same(django_dateformat.format, dateformat.format, *arguments)
            assert_same(django_dateformat.time_format, dateformat.time_format, *arguments)


@pytest.mark.parametrize("value", [None, "2020-01-02", 5])
def test_what_is_not_a_date_fails_like_django(value: object) -> None:
    for format_string in ["", "Y", "H", "x", 5]:
        assert_same(django_dateformat.format, dateformat.format, value, format_string)
        assert_same(django_dateformat.time_format, dateformat.time_format, value, format_string)


def test_every_day_of_a_leap_cycle_is_written_like_django() -> None:
    day = date(1999, 1, 1)
    while day < date(2030, 1, 1):
        assert_same(django_dateformat.format, dateformat.format, day, "D l w W o z t L S y Y")
        day += timedelta(days=1)


def test_a_failing_translation_is_raised(monkeypatch: pytest.MonkeyPatch) -> None:
    def broken(context: str | None, text: str) -> str:
        raise LookupError(text)

    monkeypatch.setattr(dateformat, "_translate", broken)
    with pytest.raises(LookupError, match="noon"):
        dateformat.format(time(12), "P")


URL_PIECES = [*"abcXYZ019", *" /%?#=&;:@+$,-_.!~*'()[]\\\"<>{}|^`", "\n", "\x00", "é", "♥", "😀", "\ud800"]
URL_PIECES += ["%41", "%2F", "%2f", "%30", "%7E", "%E2%99%A5", "%E2", "%99", "%C0", "%ED%A0%80", "%4", "%zz"]
ODD_VALUES: list[Any] = [None, "", 0, 1.5, b"ab%41\xff", bytearray(b"a b"), memoryview(b"a%41"), ["a b"]]
ODD_VALUES += [lazystr(""), lazystr("a é"), mark_safe(""), mark_safe("a é"), gettext_lazy("yes"), Path("a b/é")]


def random_url(generator: random.Random) -> Any:
    text = "".join(generator.choice(URL_PIECES) for _ in range(generator.randint(0, 12)))
    kind = generator.randrange(10)
    if kind == 0:
        return mark_safe(text)
    if kind == 1:
        return lazystr(text)
    if kind == 2:
        return text.encode("utf-8", "surrogatepass")
    return text


@pytest.mark.parametrize("name", ["iri_to_uri", "uri_to_iri", "escape_uri_path", "filepath_to_uri"])
def test_url_functions_answer_like_django(name: str) -> None:
    generator = random.Random(name)
    values = [random_url(generator) for _ in range(10_000)]
    for value in [*values, *ODD_VALUES]:
        assert_same(getattr(django_encoding, name), getattr(encoding, name), value)


def test_broken_unicode_is_repercented_like_django() -> None:
    generator = random.Random(6)
    values: list[Any] = [generator.randbytes(generator.randint(0, 12)) for _ in range(20_000)]
    for value in [*values, bytearray(b"a\xff"), "text", None, 5]:
        assert_same(django_encoding.repercent_broken_unicode, encoding.repercent_broken_unicode, value)
