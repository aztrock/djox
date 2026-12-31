"""Reading dates, times and durations from text, like `django.utils.dateparse`.

Text that isn't one gives `None`; text written like one that doesn't exist
(`"2012-04-56"`) raises `ValueError`, or `OverflowError` for a duration.
"""

from djox._core import parse_date, parse_datetime, parse_duration, parse_time

__all__ = ["parse_date", "parse_datetime", "parse_duration", "parse_time"]
