"""Pieces of `django.utils`, written in Rust (the `djox-utils` crate).

They give the same answers as Django's.

| Module         | What it does                          |
|----------------|---------------------------------------|
| `duration.py`  | Writing a `timedelta` as text         |
| `dateparse.py` | Reading dates, times and `timedelta`s |
| `http.py`      | HTTP dates, ETags, base 36 and 64     |
| `html.py`      | Escaping and other HTML helpers       |
| `text.py`      | Slugs, wrapping, truncating...        |
| `numberformat.py` | A number written with separators   |
| `dateformat.py` | A date or time written as `"j N Y"` |
| `encoding.py` | Text to URL percent codes and back    |

`html.py`, `text.py`, `numberformat.py`, `dateformat.py` and `encoding.py` need
Django installed, as they answer with its types (`SafeString`, lazy texts,
exceptions, settings, translations).

The first three work without Django too.

Django doesn't use them yet: it keeps its own versions, and code that wants
these imports them from here.
"""
