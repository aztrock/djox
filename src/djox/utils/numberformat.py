"""Writing a number with its separators, like `django.utils.numberformat`.

This file follows Django's `format()` step by step: it reads the settings and
turns the number into text (`float` and `Decimal` are written by Python). Rust
then adds the separators. Odd arguments go to Django's own function, so they
give its answer or its exception.
"""

from decimal import Decimal

from django.conf import settings
from django.utils import numberformat as django_numberformat
from django.utils.safestring import SafeString

from djox import _core

__all__ = ["format"]


def format(  # noqa: A001 - Django's name
    number: object,
    decimal_sep: str,
    decimal_pos: int | None = None,
    grouping: int | tuple[int, ...] | list[int] = 0,
    thousand_sep: str = "",
    force_grouping: bool = False,
    use_l10n: bool | None = None,
) -> str:
    """`number` (a number or its text) written with the separators given."""
    if number is None or number == "":
        return SafeString(number)  # what Django's `mark_safe()` makes, `None` too
    if use_l10n is None:
        use_l10n = True
    use_grouping = (use_l10n and settings.USE_THOUSAND_SEPARATOR) or force_grouping
    use_grouping = bool(use_grouping and grouping != 0)
    # The usual case: a whole number that needs nothing.
    if isinstance(number, int) and not use_grouping and not decimal_pos:
        return SafeString(number)

    def ask_django() -> str:
        return django_numberformat.format(
            number,  # type: ignore[arg-type]  # whatever we were given
            decimal_sep,
            decimal_pos,
            grouping,
            thousand_sep,
            force_grouping,
            use_l10n,
        )

    if not (isinstance(decimal_sep, str) and isinstance(thousand_sep, str)):
        return ask_django()  # lazy separators
    if decimal_pos is not None and not (isinstance(decimal_pos, int) and 0 <= decimal_pos < 10_000):
        return ask_django()

    value = number
    # Very large and very small floats are written as decimals.
    if isinstance(value, float) and "e" in str(value).lower():
        value = Decimal(str(value))
    if isinstance(value, Decimal):
        if not value.is_finite():
            return ask_django()  # Django 5.2 and 6.x differ here
        if decimal_pos is not None:
            # Too small to show in any of the decimals: zero.
            cutoff = Decimal("0." + "1".rjust(decimal_pos, "0"))
            if abs(value) < cutoff:
                value = Decimal(0)
        # More than 200 digits are written in scientific notation.
        _, digits, exponent = value.as_tuple()
        assert isinstance(exponent, int)  # only NaN and infinity have letters here
        if abs(exponent) + len(digits) > 200:
            coefficient, power = f"{value:e}".split("e")
            coefficient = format(
                coefficient, decimal_sep, decimal_pos, grouping, thousand_sep, force_grouping, use_l10n
            )
            return f"{coefficient}e{power}"
        number_text = f"{value:f}"
    else:
        number_text = str(value)

    group_sizes: list[int] = []
    if use_grouping:
        # A list of sizes, or one size that repeats.
        group_sizes = list(grouping) if isinstance(grouping, (tuple, list)) else [grouping, 0]
        if not group_sizes or not all(isinstance(size, int) and 0 <= size < 10_000 for size in group_sizes):
            return ask_django()
    try:
        written = _core.format_number(number_text, decimal_sep, decimal_pos, group_sizes, thousand_sep)
    except UnicodeEncodeError:
        return ask_django()
    return ask_django() if written is None else written
