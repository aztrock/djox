"""HTTP helpers, like `django.utils.http`.

Not here, so import them from Django: `urlencode()`,
`parse_header_parameters()` and `url_has_allowed_host_and_scheme()`.
"""

from djox._core import (
    base36_to_int,
    content_disposition_header,
    escape_leading_slashes,
    http_date,
    int_to_base36,
    is_same_domain,
    parse_etags,
    parse_http_date,
    parse_http_date_safe,
    quote_etag,
    urlsafe_base64_decode,
    urlsafe_base64_encode,
)

__all__ = [
    "base36_to_int",
    "content_disposition_header",
    "escape_leading_slashes",
    "http_date",
    "int_to_base36",
    "is_same_domain",
    "parse_etags",
    "parse_http_date",
    "parse_http_date_safe",
    "quote_etag",
    "urlsafe_base64_decode",
    "urlsafe_base64_encode",
]
