"""`djox.utils.html`, `text` and `numberformat` answer exactly like Django.

Django's own tests for these functions run in `tests/django_suite/utils_tests`.
Here both versions get the same generated values, right and wrong ones, and
must give the same answer, of the same type, or raise the same exception.
"""

import random
import sys
from collections.abc import Callable
from decimal import Decimal
from typing import Any

import pytest
from django.test import override_settings
from django.utils import html as django_html
from django.utils import numberformat as django_numberformat
from django.utils import text as django_text
from django.utils.functional import Promise, lazystr
from django.utils.safestring import SafeString, mark_safe
from django.utils.translation import gettext_lazy

from djox.utils import html, numberformat, text

# Characters with special treatment somewhere: HTML and JavaScript ones, the
# spaces and line ends only Python knows, letters that change size under
# `lower()` or `upper()`, combining accents, and a half character (surrogate).
ODD = [*"&<>\"'\\=-;`._/", *"\n\n\r\t\x0b\x0c\x00\x1c\x1f\x7f\x85\x9f\xa0\u1680\u2028\u2029\u3000\u200b"]
ODD += [*"éÑßİıΣςǅﬁ½²\u0661\uff11\u212a\u0345\u0301\u030a\u0e31中ㄱ😀\U00016d70\ua7cb\ud800"]
PLAIN = [*"abcXYZ019", *"abcXYZ019", " ", " ", " "]
TAGS = ["<p>", "</p>", "<br>", " <", "> ", ">\n<", "\n\n", "\r\n"]


def random_text(generator: random.Random, longest: int = 16) -> str:
    """Mostly plain text, so whole words and lines appear, with odd pieces."""
    pieces = generator.choice([PLAIN, PLAIN + ODD, PLAIN + ODD + TAGS])
    return "".join(generator.choice(pieces) for _ in range(generator.randint(0, longest)))


def random_value(generator: random.Random) -> Any:
    """A text as a `str`, a `SafeString` or a lazy string."""
    value = random_text(generator)
    kind = generator.randrange(10)
    if kind == 0:
        return mark_safe(value)
    if kind == 1:
        return lazystr(value)
    return value


def outcome(function: Callable[..., Any], *values: Any) -> Any:
    """What `function` answers and its type, or its exception."""
    try:
        answer = function(*values)
        if isinstance(answer, Promise):
            return "lazy", outcome(str, answer)
        if hasattr(answer, "__next__"):
            answer = list(answer)
        return type(answer), answer
    except Exception as error:
        return "raised", type(error), str(error)


def assert_same(expected: Callable[..., Any], actual: Callable[..., Any], *values: Any) -> None:
    assert outcome(actual, *values) == outcome(expected, *values), (actual.__name__, values)


HTML_FUNCTIONS = ["escape", "escapejs", "linebreaks", "avoid_wrapping", "strip_spaces_between_tags"]
TEXT_FUNCTIONS = [
    "capfirst",
    "normalize_newlines",
    "phone2numeric",
    "camel_case_to_spaces",
    "get_valid_filename",
    "slugify",
    "smart_split",
    "unescape_string_literal",
]
ODD_VALUES = [None, "", 0, 5, 1.5, b"ab", ["a b"], lazystr(""), mark_safe(""), mark_safe("Ab <c> d")]


@pytest.mark.parametrize("name", HTML_FUNCTIONS)
def test_html_functions_answer_like_django(name: str) -> None:
    generator = random.Random(name)
    values = [random_value(generator) for _ in range(5_000)]
    for value in [*values, *ODD_VALUES]:
        assert_same(getattr(django_html, name), getattr(html, name), value)


def test_every_character_is_escaped_like_django() -> None:
    every_character = "".join(map(chr, range(0xD800))) + "".join(map(chr, range(0xE000, sys.maxunicode + 1)))
    for name in ["escape", "escapejs", "avoid_wrapping", "strip_spaces_between_tags"]:
        assert_same(getattr(django_html, name), getattr(html, name), every_character)
    # Each character between two tags: which ones count as spaces.
    between_tags = ">" + "<>".join(map(chr, range(0x3100))) + "<"
    assert_same(django_html.strip_spaces_between_tags, html.strip_spaces_between_tags, between_tags)


def test_linebreaks_can_escape_like_django() -> None:
    generator = random.Random(1)
    for _ in range(5_000):
        assert_same(django_html.linebreaks, html.linebreaks, random_value(generator), generator.choice([True, 0]))


@pytest.mark.parametrize("name", TEXT_FUNCTIONS)
def test_text_functions_answer_like_django(name: str) -> None:
    generator = random.Random(name)
    values = [random_value(generator) for _ in range(5_000)]
    for value in [*values, *ODD_VALUES]:
        assert_same(getattr(django_text, name), getattr(text, name), value)


def test_every_character_is_treated_like_django() -> None:
    every_character = "".join(map(chr, range(0xD800))) + "".join(map(chr, range(0xE000, sys.maxunicode + 1)))
    for name in ["get_valid_filename", "slugify", "smart_split", "camel_case_to_spaces", "phone2numeric"]:
        assert_same(getattr(django_text, name), getattr(text, name), every_character)
    assert_same(django_text.slugify, text.slugify, every_character, True)
    assert_same(django_text.wrap, text.wrap, every_character, 3)
    assert_same(django_text.Truncator(every_character).words, text.Truncator(every_character).words, 100_000)
    for start in range(0x3100):  # each character first, for `capfirst()`
        assert_same(django_text.capfirst, text.capfirst, chr(start) + "a")


def test_slugify_keeps_unicode_like_django() -> None:
    generator = random.Random(2)
    for _ in range(5_000):
        assert_same(django_text.slugify, text.slugify, random_value(generator), True)


def test_quoted_words_are_split_and_unescaped_like_django() -> None:
    generator = random.Random(3)
    pieces = ['"', '"', "'", "'", "\\", "\\", "a", "b", " ", " ", "\n", "\x1c", "\xa0", "é"]
    for _ in range(20_000):
        value = "".join(generator.choice(pieces) for _ in range(generator.randint(0, 12)))
        assert_same(django_text.smart_split, text.smart_split, value)
        assert_same(django_text.unescape_string_literal, text.unescape_string_literal, value)
        assert_same(django_text.unescape_string_literal, text.unescape_string_literal, f'"{value}"')


def test_wrap_breaks_lines_like_django() -> None:
    generator = random.Random(4)
    for _ in range(20_000):
        assert_same(django_text.wrap, text.wrap, random_value(generator), generator.randint(1, 12))
    for value in ["", "a b", "a\n", " ", None, 5, mark_safe("ab cd"), lazystr("ab cd")]:
        for width in [0, -1, 1, 2.5, "3", None, True, 10**30]:
            assert_same(django_text.wrap, text.wrap, value, width)


@pytest.mark.parametrize("method", ["chars", "words"])
def test_truncator_cuts_like_django(method: str) -> None:
    generator = random.Random(method)
    markers: list[Any] = [
        None,
        "",
        "…",
        "...",
        "%(truncated_text)s>>",
        "100%",
        "%% %(truncated_text)s",
        "%s %(truncated_text)s",
    ]
    markers += ["e\u0301", "\u030a\u030a", "%(other)s %(truncated_text)s", gettext_lazy("more")]
    for _ in range(20_000):
        value = random_value(generator)
        arguments = (generator.randint(-1, 14), generator.choice(markers))
        assert_same(getattr(django_text.Truncator(value), method), getattr(text.Truncator(value), method), *arguments)
    values: list[Any] = [None, 5, mark_safe("abc"), "a b c"]
    for value in values:
        for number in [0, 2, 100, "2", "x", None, 2.9, 10**30]:
            assert_same(getattr(django_text.Truncator(value), method), getattr(text.Truncator(value), method), number)


def test_truncator_hands_html_to_django() -> None:
    value = "<p><b>one two three</b></p>"
    assert text.Truncator(value).chars(5, html=True) == django_text.Truncator(value).chars(5, html=True)
    assert text.Truncator(value).words(2, html=True) == django_text.Truncator(value).words(2, html=True)


def random_number(generator: random.Random) -> Any:
    kind = generator.randrange(5)
    if kind == 0:
        return generator.randint(-(10**20), 10**20)
    if kind == 1:
        return generator.uniform(-1, 1) * 10.0 ** generator.randint(-25, 25)
    if kind == 2:
        return Decimal(generator.randint(-(10**12), 10**12)).scaleb(generator.randint(-250, 250))
    digits = "".join(generator.choice("0123456789") for _ in range(generator.randint(0, 12)))
    point = generator.randint(0, len(digits))
    return generator.choice(["", "-"]) + digits[:point] + generator.choice(["", "."]) + digits[point:]


@pytest.mark.parametrize("use_thousand_separator", [True, False])
def test_numbers_are_written_like_django(use_thousand_separator: bool) -> None:
    generator = random.Random(5)
    groupings: list[Any] = [0, 0, 1, 2, 3, 3, (3, 0), (3, 2, 0), [2, 3], (0, 3), (3, -1), -1, [], "3", None]
    values: list[Any] = [None, "", True, False, "-", ".", "1.2.3", "abc", "١٢٣٤٥", float("nan"), float("inf")]
    values += [Decimal("NaN"), Decimal("-Infinity"), Decimal("-0.00"), lazystr("12345"), mark_safe("12345")]
    with override_settings(USE_THOUSAND_SEPARATOR=use_thousand_separator):
        for value in [*values, *(random_number(generator) for _ in range(15_000))]:
            arguments = (
                value,
                generator.choice([".", ",", "", "<d>"]),
                generator.choice([None, None, 0, 1, 2, 5, -1]),
                generator.choice(groupings),
                generator.choice([",", ".", " ", "\xa0", "<>", ""]),
                generator.choice([False, False, True]),
                generator.choice([None, True, False]),
            )
            assert_same(django_numberformat.format, numberformat.format, *arguments)
        assert_same(django_numberformat.format, numberformat.format, 12345, lazystr("."), 2, 3, lazystr(","), True)


def test_arguments_can_be_passed_by_django_names() -> None:
    assert html.escape(text="<") == SafeString("&lt;")
    assert html.linebreaks(value="a", autoescape=True) == "<p>a</p>"
    assert text.wrap(text="a b", width=1) == "a\nb"
    assert text.slugify(value="A b", allow_unicode=True) == "a-b"
    assert text.unescape_string_literal(s="'a'") == "a"
    assert numberformat.format(number=1, decimal_sep=".", decimal_pos=1) == "1.0"
