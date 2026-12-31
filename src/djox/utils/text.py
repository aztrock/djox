"""Text helpers, like `django.utils.text`.

Rust does the text work; this file does what is about Django (lazy texts,
exceptions, translations) and the steps that depend on the running Python's
Unicode version: `lower()`, `upper()` and normalizing. A text that Rust can't
hold (half a character, a "surrogate") goes to Django's own function.

`Truncator` is Django's for plain text; truncating HTML is handed to Django.
Not here, so import them from Django: `get_text_list()`, `format_lazy()` and
the gzip helpers.
"""

import sys
import unicodedata
from collections.abc import Iterator

from django.core.exceptions import SuspiciousFileOperation
from django.utils import text as django_text
from django.utils.functional import cached_property, keep_lazy_text

from djox import _core

__all__ = [
    "Truncator",
    "camel_case_to_spaces",
    "capfirst",
    "get_valid_filename",
    "normalize_newlines",
    "phone2numeric",
    "slugify",
    "smart_split",
    "unescape_string_literal",
    "wrap",
]


@keep_lazy_text
def capfirst(x: object) -> object:
    """The first letter in upper case. An empty value comes back as it is."""
    if not x:
        return x
    if not isinstance(x, str):
        x = str(x)
    # Which letter is the capital of a non-ASCII one is Python's to say.
    if x[0].isascii():
        try:
            return _core.capfirst(x)
        except UnicodeEncodeError:
            pass
    return x[0].upper() + x[1:]


@keep_lazy_text
def wrap(text: str, width: int) -> str:
    """Long lines broken between words; the line breaks there were stay."""
    # Odd arguments go to Django, so they give its answer or its exception.
    if isinstance(text, str) and type(width) is int and 0 < width <= sys.maxsize:
        try:
            return _core.wrap(text, width)
        except UnicodeEncodeError:
            pass
    return django_text.wrap(text, width)


@keep_lazy_text
def normalize_newlines(text: str) -> str:
    """`\\r\\n` and `\\r` as `\\n`."""
    try:
        return _core.normalize_newlines(str(text))
    except UnicodeEncodeError:
        return django_text.normalize_newlines(text)


@keep_lazy_text
def phone2numeric(phone: str) -> str:
    """The letters of a phone number as the digits of their keys."""
    if isinstance(phone, str):
        try:
            return _core.letters_to_digits(phone.lower())
        except UnicodeEncodeError:
            pass
    return django_text.phone2numeric(phone)  # not a text: Django's exception


def camel_case_to_spaces(value: str) -> str:
    """`"CamelCase"` to `"camel case"`."""
    if isinstance(value, str):
        try:
            # `strip()` and `lower()` are Python's, for its Unicode version.
            return _core.space_before_capitals(value).strip().lower()
        except UnicodeEncodeError:
            pass
    return django_text.camel_case_to_spaces(value)  # not a text: Django's exception


@keep_lazy_text
def get_valid_filename(name: str) -> str:
    """A text made into a safe file name, or `SuspiciousFileOperation`."""
    try:
        filename = _core.get_valid_filename(str(name))
    except UnicodeEncodeError:
        return django_text.get_valid_filename(name)
    if filename is None:
        raise SuspiciousFileOperation(f"Could not derive file name from '{name}'")
    return filename


@keep_lazy_text
def slugify(value: str, allow_unicode: bool = False) -> str:
    """A text made into a part of a URL."""
    text = str(value)
    if allow_unicode:
        text = unicodedata.normalize("NFKC", text)
    else:
        text = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode("ascii")
    try:
        return _core.slugify(text.lower())
    except UnicodeEncodeError:
        return django_text.slugify(value, allow_unicode)


def smart_split(text: str) -> Iterator[str]:
    """The words of a text, quoted phrases whole."""
    try:
        words = _core.smart_split(str(text))
    except UnicodeEncodeError:
        yield from django_text.smart_split(text)
        return
    yield from words


@keep_lazy_text
def unescape_string_literal(s: str) -> str:
    """A quoted string to its text, or `ValueError`."""
    if isinstance(s, str):
        try:
            text = _core.unescape_string_literal(s)
        except UnicodeEncodeError:
            text = None
        if text is not None:
            return text
    # Not a string literal: Django raises its own `ValueError`.
    return django_text.unescape_string_literal(s)


class Truncator:
    """Cuts a text after some characters or words, like Django's `Truncator`."""

    def __init__(self, text: object) -> None:
        self._original = text

    @cached_property
    def _text(self) -> str:
        """The text, made the first time it is needed (it may be lazy)."""
        return str(self._original)

    def chars(self, num: int, truncate: str | None = None, html: bool = False) -> str:
        """At most `num` characters, ending in `truncate` (`…`) if cut."""
        # HTML, and a lazy `truncate`, are Django's job.
        if html or not (truncate is None or isinstance(truncate, str)):
            return django_text.Truncator(self._text).chars(num, truncate, html)
        length = min(int(num), sys.maxsize)
        if length <= 0:
            return ""
        text = unicodedata.normalize("NFC", self._text)
        # Django's marker (`…`, translated) takes some of the room.
        marker_text = django_text.add_truncation_text("", truncate)
        try:
            kept = _core.kept_chars(text, length, marker_text)
        except UnicodeEncodeError:
            return django_text.Truncator(self._text).chars(num, truncate)
        if kept is None:
            return text
        return django_text.add_truncation_text(kept, truncate)

    def words(self, num: int, truncate: str | None = None, html: bool = False) -> str:
        """At most `num` words, ending in `truncate` (`…`) if cut."""
        if html or not (truncate is None or isinstance(truncate, str)):
            return django_text.Truncator(self._text).words(num, truncate, html)
        length = min(int(num), sys.maxsize)
        if length <= 0:
            return ""
        try:
            words, was_cut = _core.first_words(self._text, length)
        except UnicodeEncodeError:
            return django_text.Truncator(self._text).words(num, truncate)
        if was_cut:
            return django_text.add_truncation_text(words, truncate)
        return words
