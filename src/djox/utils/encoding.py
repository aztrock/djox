"""Text to URL percent codes and back, like `django.utils.encoding`.

Rust does the text work. A value that isn't a plain text goes to Django's own
function, so it gives its answer or its exception.

Not here, so import them from Django: `force_str()`, `force_bytes()`,
`smart_str()`, `smart_bytes()` and `punycode()`.
"""

from django.utils import encoding as django_encoding
from django.utils.encoding import force_bytes
from django.utils.functional import Promise
from django.utils.safestring import SafeString

from djox import _core

__all__ = ["escape_uri_path", "filepath_to_uri", "iri_to_uri", "repercent_broken_unicode", "uri_to_iri"]

# Another subclass of `str` could change how it is encoded.
_PLAIN_TEXT_TYPES = (str, SafeString)


def iri_to_uri(iri: object) -> str | None:
    """A text as ASCII, with percent codes, keeping what a URL reserves."""
    if iri is None:
        return iri
    if isinstance(iri, Promise):
        iri = str(iri)
    # An empty text is given back as it is, which Django does.
    if type(iri) in _PLAIN_TEXT_TYPES and iri:
        try:
            return _core.iri_to_uri(iri)  # type: ignore[arg-type]  # checked just above
        except UnicodeEncodeError:
            pass
    return django_encoding.iri_to_uri(iri)  # type: ignore[call-overload,no-any-return]  # whatever we got


def uri_to_iri(uri: object) -> str | None:
    """Percent codes back to characters, where that keeps the meaning."""
    if uri is None:
        return uri
    return _core.uri_to_iri(force_bytes(uri))


def escape_uri_path(path: str) -> str:
    """The path of a URL, quoted."""
    if type(path) in _PLAIN_TEXT_TYPES and path:
        try:
            return _core.escape_uri_path(path)
        except UnicodeEncodeError:
            pass
    return django_encoding.escape_uri_path(path)


def filepath_to_uri(path: object) -> str | None:
    """A file path (a text or a `Path`) as part of a URL."""
    if path is None:
        return path
    text = str(path)
    if type(text) in _PLAIN_TEXT_TYPES:
        try:
            return _core.filepath_to_uri(text)
        except UnicodeEncodeError:
            pass
    return django_encoding.filepath_to_uri(text)


def repercent_broken_unicode(path: bytes) -> bytes:
    """The bytes with those that are not valid UTF-8 as percent codes."""
    if type(path) is bytes:
        return _core.repercent_broken_unicode(path)
    return django_encoding.repercent_broken_unicode(path)
