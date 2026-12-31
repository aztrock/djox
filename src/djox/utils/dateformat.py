"""Writing a date or time following a format string, like `django.utils.dateformat`.

`format(value, "j N Y, H:i")` gives Django's answer. This file reads the value
(its numbers, and what its time zone says about that moment) and Rust writes
the text, asking Django for the translated words.

Django's own function answers, so with its exceptions too, when:

- the value is not exactly a `date`, `datetime` or `time` (a subclass may
  change anything);
- its `tzinfo` is not `datetime.timezone` or `zoneinfo.ZoneInfo`;
- a specifier needs what Python knows and Rust doesn't, like `U` on a `datetime`
  without a time zone (the machine's clock settings decide), or anything the
  value doesn't have (an error).
"""

from datetime import date, datetime, time, timezone
from zoneinfo import ZoneInfo

from django.utils import dateformat as django_dateformat
from django.utils.timezone import get_default_timezone
from django.utils.translation import gettext, pgettext

from djox import _core

__all__ = ["format", "time_format"]

# The specifiers that need the time zone: only for them is it asked.
_TIME_ZONE_SPECIFIERS = frozenset("eIOTZrcU")
# Of those, the ones that still use an aware value's offset when its clock time
# happens twice (or never): the others write nothing then.
_OFFSET_SPECIFIERS = frozenset("rcU")
_KNOWN_TIME_ZONES = (timezone, ZoneInfo)


def format(value: date | time, format_string: str) -> str:  # noqa: A001 - Django's name
    """A `date`, `datetime` or `time` written following `format_string`."""
    written = _write(value, str(format_string), with_date=True)
    if written is None:
        return django_dateformat.format(value, format_string)
    return written


def time_format(value: date | time, format_string: str) -> str:
    """Like `format()`, with only the specifiers about the time and time zone."""
    written = _write(value, str(format_string), with_date=False)
    if written is None:
        # A `date` is accepted too (without time specifiers), whatever the stubs say.
        return django_dateformat.time_format(value, format_string)  # type: ignore[arg-type]
    return written


def _write(value: object, format_string: str, with_date: bool) -> str | None:
    """The text written by Rust, or `None` to ask Django."""
    date_parts = time_parts = time_zone = None
    # `type(...) is` and not `isinstance()`: subclasses go to Django.
    if type(value) is datetime:
        tzinfo = value.tzinfo
        if tzinfo is not None and type(tzinfo) not in _KNOWN_TIME_ZONES:
            return None
        if tzinfo is None and "U" in format_string:
            return None  # the machine's clock settings decide: don't write the rest twice
        if with_date:
            date_parts = (value.year, value.month, value.day)
        time_parts = (value.hour, value.minute, value.second, value.microsecond)
        # `isdisjoint()` is true when the two share nothing.
        if not _TIME_ZONE_SPECIFIERS.isdisjoint(format_string):
            zone = tzinfo or get_default_timezone()
            offset = zone.utcoffset(value)
            assert offset is not None  # the known time zones always have one
            if offset != zone.utcoffset(value.replace(fold=not value.fold)):
                # A time that happens twice, or never: Django treats it as
                # having no time zone.
                if tzinfo is not None and not _OFFSET_SPECIFIERS.isdisjoint(format_string):
                    return None
            elif offset.microseconds:
                return None
            else:
                time_zone = (
                    offset.days * 86400 + offset.seconds,
                    zone.tzname(value) or "",
                    bool(zone.dst(value)),
                    tzinfo is not None,
                )
    elif type(value) is date:
        # A day's midnight in some time zone: Django's job too.
        if "r" in format_string or "U" in format_string:
            return None
        if with_date:
            date_parts = (value.year, value.month, value.day)
    elif type(value) is time:
        time_parts = (value.hour, value.minute, value.second, value.microsecond)
    else:
        return None
    try:
        return _core.format_moment(format_string, date_parts, time_parts, time_zone, _translate)
    except UnicodeEncodeError:
        return None  # half a character (a "surrogate"), which Rust text can't hold


def _translate(context: str | None, text: str) -> str:
    """A word of a date in the active language."""
    return gettext(text) if context is None else pgettext(context, text)
