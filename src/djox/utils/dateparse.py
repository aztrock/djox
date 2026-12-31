"""Reading durations from text, like `django.utils.dateparse`.

Only `parse_duration()` for now. Dates and times will follow.
"""

from djox._core import parse_duration

__all__ = ["parse_duration"]
