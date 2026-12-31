"""HTML helpers, like `django.utils.html`.

Rust does the text work; this file does what is about Django: lazy texts stay
lazy (`keep_lazy`) and safe HTML is marked as `SafeString`. A text that Rust
can't hold (half a character, a "surrogate") goes to Django's own function.

Not here, so import them from Django: `strip_tags()`, `urlize()`,
`json_script()`, `format_html()` and the rest.
"""

from django.utils import html as django_html
from django.utils.functional import keep_lazy, keep_lazy_text
from django.utils.safestring import SafeString

from djox import _core

__all__ = ["avoid_wrapping", "escape", "escapejs", "linebreaks", "strip_spaces_between_tags"]

# Django 6.x also escapes the control characters from 127 to 159 in
# JavaScript, and 5.2 doesn't. Ask the installed Django which it does.
_ESCAPES_HIGH_CONTROL_CHARACTERS = django_html.escapejs("\x7f") != "\x7f"


@keep_lazy(SafeString)
def escape(text: object) -> SafeString:
    """`&`, `<`, `>`, `"` and `'` as HTML entities, even in safe text."""
    try:
        return SafeString(_core.escape(str(text)))
    except UnicodeEncodeError:
        return django_html.escape(text)


@keep_lazy(SafeString)
def escapejs(value: object) -> SafeString:
    """A text for inside a JavaScript string."""
    try:
        return SafeString(_core.escapejs(str(value), _ESCAPES_HIGH_CONTROL_CHARACTERS))
    except UnicodeEncodeError:
        return django_html.escapejs(value)


@keep_lazy_text
def linebreaks(value: object, autoescape: bool = False) -> str:
    """Newlines as `<p>` and `<br>`."""
    try:
        return _core.linebreaks(str(value), bool(autoescape))
    except UnicodeEncodeError:
        return django_html.linebreaks(value, autoescape)


def avoid_wrapping(value: str) -> str:
    """Spaces as non-breaking spaces. Like Django's, it doesn't take lazy texts."""
    if isinstance(value, str):
        try:
            return _core.avoid_wrapping(value)
        except UnicodeEncodeError:
            pass
    return django_html.avoid_wrapping(value)


@keep_lazy_text
def strip_spaces_between_tags(value: str) -> str:
    """Removes the spaces between two tags."""
    try:
        return _core.strip_spaces_between_tags(str(value))
    except UnicodeEncodeError:
        return django_html.strip_spaces_between_tags(value)
