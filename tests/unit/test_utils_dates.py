"""`djox.utils`'s dates and times are exactly Django's.

Django's own tests for these functions run in `tests/django_suite/utils_tests`.
Here both versions read the same generated texts, mostly slightly wrong ones,
and must give the same value or raise the same exception.

The answers depend on the Python that runs: `fromisoformat()`, which Django
tries first, changed in 3.14 (and in some of its patch releases).
"""

import datetime
import random
from collections.abc import Callable
from typing import Any

import pytest
from django.utils import dateparse as django_dateparse

from djox.utils import dateparse

NAMES = ["parse_date", "parse_time", "parse_datetime"]

DATES = ["2012-04-23", "2012-4-9", "20120423", "2012-W17-1", "2012W171", "2012-W17", "2012W17", "2015-W53-7"]
# Days at the edges: of months, leap years and Python's years.
DATES += ["2012-02-29", "1900-02-29", "2012-12-31", "0001-01-01", "9999-12-31", "0000-W52-7", "9999-W52-7"]
SEPARATORS = ["T", "T", " ", "x", "-", "0", "é", "😀", "\ud800"]
CLOCKS = ["09:15", "9:5", "09", "0915", "09:15:00", "091500", "4:8:16", "10:20:30.4", "10:20:30,123456789"]
CLOCKS += ["24:00", "24:00:00.000000", "240000", "23:59:59.999999"]
OFFSETS = ["", "", "Z", "+02", "-02", "+0230", "-02:30", "+02:30:15", "+02:30:15.123", " +0230", "  -00:00"]
OFFSETS += ["+00:00", "+00:00:00.5", "-00:00:00.000001", "+23:59", "+24:00", "-2400", "+99", "\u2003Z", "\x1f+01", "z"]
# What gets typed into the valid texts to break them, in subtle ways too.
CHARACTERS = "0123456789" * 3 + "-:.,+ TWZz\n\t\r\x00\x1c\x85\xa0\u2028\u3000\u200b\ud800é٣０²"  # noqa: RUF001 (odd characters on purpose)


def outcome(function: Callable[[Any], Any], value: Any) -> Any:
    """What `function` answers, or the class of the exception it raises.

    Equal times can be written differently, so the answer is described in full:
    its type, its text, and its time zone (kind, offset and name).
    """
    try:
        result = function(value)
    except Exception as error:
        return type(error)
    time_zone = None
    if isinstance(result, datetime.datetime) and result.tzinfo is not None:
        is_utc = result.tzinfo is datetime.UTC
        time_zone = (type(result.tzinfo), is_utc, result.utcoffset(), result.tzname())
    elif isinstance(result, datetime.time):
        assert result.tzinfo is None
    return (type(result), str(result), time_zone)


def change(generator: random.Random, text: str) -> str:
    """`text` with one small mistake: two characters swapped, or one gone, added or replaced."""
    position = generator.randrange(len(text) + 1)
    kind = generator.choice(["swap", "drop", "insert", "replace"])
    if kind == "swap":
        return text[:position] + text[position : position + 2][::-1] + text[position + 2 :]
    if kind == "drop":
        return text[:position] + text[position + 1 :]
    if kind == "insert":
        return text[:position] + generator.choice(CHARACTERS) + text[position:]
    return text[:position] + generator.choice(CHARACTERS) + text[position + 1 :]


def random_text(generator: random.Random) -> str:
    """A date, a time or both, as often as not with mistakes."""
    date = generator.choice(DATES)
    clock = generator.choice(CLOCKS) + generator.choice(OFFSETS)
    kind = generator.choice(["date", "time", "datetime", "datetime"])
    if kind == "date":
        text = date
    elif kind == "time":
        text = generator.choice(["", "", "T"]) + clock
    else:
        text = date + generator.choice(SEPARATORS) + clock
    for _ in range(generator.choice([0, 0, 1, 1, 2, 3])):
        text = change(generator, text)
    return text


@pytest.mark.parametrize("name", NAMES)
def test_slightly_wrong_texts_are_read_like_django(name: str) -> None:
    django_function = getattr(django_dateparse, name)
    djox_function = getattr(dateparse, name)
    generator = random.Random(name)
    values_read = 0
    for _ in range(60_000):
        text = random_text(generator)
        expected = outcome(django_function, text)
        assert outcome(djox_function, text) == expected, repr(text)
        values_read += isinstance(expected, tuple) and expected[0] is not type(None)
    assert values_read > 1_000  # the mix isn't only nonsense


@pytest.mark.parametrize("name", NAMES)
def test_every_date_separator_clock_and_offset_is_read_like_django(name: str) -> None:
    django_function = getattr(django_dateparse, name)
    djox_function = getattr(dateparse, name)
    texts = DATES + [clock + offset for clock in CLOCKS for offset in OFFSETS]
    texts += [f"{date}{separator}12:30" for date in DATES for separator in SEPARATORS]
    texts += [f"2012-12-31T{clock}{offset}" for clock in CLOCKS for offset in OFFSETS]
    for text in texts:
        assert outcome(djox_function, text) == outcome(django_function, text), repr(text)


class Text(str):
    """A subclass of `str`, like Django's `SafeString`."""


ODD_VALUES: list[Any] = [
    "",
    "\n",
    "9" * 400,
    "\ud800",
    "2012-04-23\ud800\ud800",
    "2012-04-23\ud80010:0",
    Text("2012-04-23"),
    None,
    5,
    b"2012",
]


@pytest.mark.parametrize("name", NAMES)
@pytest.mark.parametrize("value", ODD_VALUES)
def test_odd_values_are_treated_like_django(name: str, value: Any) -> None:
    django_function = getattr(django_dateparse, name)
    assert outcome(getattr(dateparse, name), value) == outcome(django_function, value)
