"""`djox.utils`'s durations are exactly Django's.

Django's own tests for these functions run in `tests/django_suite/utils_tests`.
Here both versions get the same generated values, also strange ones, and must
give the same answer or raise the same exception.
"""

import datetime
import random
from collections.abc import Callable
from typing import Any

import pytest
from django.utils import dateparse as django_dateparse
from django.utils import duration as django_duration

from djox.utils import dateparse, duration

# Pieces of the texts `parse_duration()` reads, right and wrong ones, to mix at random.
NUMBERS = ["0", "1", "07", "30", "59", "61", "999999999", "1000000000", "1.5", "0,25", "0.0000005", "٣"]
UNITS = ["", " ", " day", " days", " days, ", " days ", ":", ":", ".", ",", "D", "DT", "H", "M", "S"]
STARTS = ["", "", "-", "+", "P", "PT", "-P", "+PT", " "]
ENDS = ["", "", "", "\n", " ", "S"]


def outcome(function: Callable[[Any], Any], value: Any) -> Any:
    """What `function` answers, or the class of the exception it raises."""
    try:
        return function(value)
    except Exception as error:
        return type(error)


def random_text(generator: random.Random) -> str:
    parts = [generator.choice(STARTS)]
    for _ in range(generator.randint(1, 4)):
        parts.append(generator.choice(NUMBERS))
        parts.append(generator.choice(UNITS))
    parts.append(generator.choice(ENDS))
    return "".join(parts)


def random_iso_text(generator: random.Random) -> str:
    """A valid ISO 8601 duration whose fractions need rounding."""
    clock = ""
    for unit in "HMS":
        if generator.random() < 0.7:
            clock += f"{generator.uniform(0, 100):.{generator.randint(1, 12)}f}{unit}"
    return f"{generator.choice(['', '-'])}P{generator.uniform(0, 1000):.{generator.randint(1, 12)}f}DT{clock}"


def test_parse_duration_reads_mixed_up_texts_like_django() -> None:
    generator = random.Random(1)
    durations_read = 0
    for _ in range(50_000):
        text = random_text(generator)
        expected = outcome(django_dateparse.parse_duration, text)
        assert outcome(dateparse.parse_duration, text) == expected, repr(text)
        durations_read += isinstance(expected, datetime.timedelta)
    assert durations_read > 1_000  # the mix isn't only nonsense


def test_parse_duration_rounds_fractions_like_django() -> None:
    generator = random.Random(2)
    for _ in range(50_000):
        text = random_iso_text(generator)
        expected = django_dateparse.parse_duration(text)
        assert expected is not None
        assert dateparse.parse_duration(text) == expected, repr(text)


@pytest.mark.parametrize("value", ["", "\n", "9" * 400, "\ud800", None, 5, b"30"])
def test_parse_duration_treats_odd_values_like_django(value: Any) -> None:
    assert outcome(dateparse.parse_duration, value) == outcome(django_dateparse.parse_duration, value)


@pytest.mark.parametrize("name", ["duration_string", "duration_iso_string", "duration_microseconds"])
def test_durations_are_written_like_django(name: str) -> None:
    generator = random.Random(3)
    longest = -(datetime.timedelta.min // datetime.timedelta.resolution)
    durations = [
        datetime.timedelta(0),
        datetime.timedelta.min,
        datetime.timedelta.max,
        datetime.timedelta(microseconds=-1),
        # The opposite of this one is past Python's limits.
        datetime.timedelta.min + datetime.timedelta(microseconds=1),
    ]
    for size in [10**3, 10**8, 10**13, longest]:
        for _ in range(2_000):
            durations.append(datetime.timedelta(microseconds=generator.randint(-size, size)))
    for value in durations:
        assert outcome(getattr(duration, name), value) == outcome(getattr(django_duration, name), value), repr(value)
