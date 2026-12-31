"""Pieces of `django.utils`, written in Rust (the `djox-utils` crate).

They work with or without Django, and give the same answers as Django's.

| Module         | What it does                          |
|----------------|---------------------------------------|
| `duration.py`  | Writing a `timedelta` as text         |
| `dateparse.py` | Reading a `timedelta` from text       |
| `http.py`      | HTTP dates, ETags, base 36 and 64     |

Django doesn't use them yet: it keeps its own versions, and code that wants
these imports them from here.
"""
