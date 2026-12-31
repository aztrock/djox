"""Decides, field by field, what Rust can represent and what it asks DRF's field.

DRF turns an object into a dict by calling, for every field of every object,
`field.get_attribute(object)` and `field.to_representation(value)`, each of
them a few Python calls. For DRF's own fields what those calls do is known,
so Rust (`src/serializers.rs`) can do the same without them.

A *plan* lists a serializer's readable fields and, for each, its *kind*: how
to represent it. It is made once per serializer object, from its fields as
they are then. A field gets a Rust kind only when its class is exactly DRF's
and nobody replaced the methods Rust stands in for; any other field is of the
kind `"ask"`, and Rust calls it as DRF would.

Making a plan takes about as long as what it saves for two or three objects,
so a serializer gets one only for `FEWEST_OBJECTS_FOR_A_PLAN` or more. DRF's
own methods represent fewer.
"""

import decimal
import functools
import inspect
from typing import Any

from django.core.signals import setting_changed
from django.db import models
from django.db.models.fields.related_descriptors import ForeignKeyDeferredAttribute
from rest_framework import fields, relations, serializers
from rest_framework.settings import api_settings

from djox import _core

# DRF's methods, as they are when djox is imported, to notice replaced ones.
DRF_TO_REPRESENTATION = serializers.Serializer.to_representation
DRF_LIST_TO_REPRESENTATION = serializers.ListSerializer.to_representation
DRF_READABLE_FIELDS = serializers.Serializer._readable_fields

# The kinds that need nothing but the field's class.
KINDS_BY_CLASS: dict[type, str] = {
    fields.BooleanField: "boolean",
    fields.CharField: "text",
    fields.EmailField: "text",
    fields.SlugField: "text",
    fields.URLField: "text",
    fields.RegexField: "text",
    fields.IPAddressField: "text",
    fields.IntegerField: "integer",
    fields.FloatField: "float",
    fields.ReadOnlyField: "as_is",
}

# A kind and what Rust needs to know about the field, like `("choice", choices)`.
Kind = tuple[Any, ...]
ASK: Kind = ("ask",)

# With fewer objects than this, making the plan costs more than Rust saves.
# It matters for serializers built again and again for a few objects each, like
# `return ChildSerializer(parent.children, many=True).data` in a method field.
FEWEST_OBJECTS_FOR_A_PLAN = 3

# How many times Django's settings changed (tests use `override_settings`):
# a plan made before a change is made again.
settings_changes = 0


def count_settings_change(**kwargs: Any) -> None:
    """Django's `setting_changed` receiver."""
    global settings_changes
    settings_changes += 1


setting_changed.connect(count_settings_change)


class FastRepresentation:
    """The `to_representation()` of djox's serializers (mixed in before DRF's class)."""

    def to_representation(self, instance: Any) -> Any:
        """The dict DRF would build for `instance`."""
        if not (drf_comes_next(self) and is_worth_a_plan(self)):
            # Too few objects, or another class between djox's and DRF's that changes the result.
            return super().to_representation(instance)  # type: ignore[misc]  # DRF's class has it
        return plan_for(self).represent(instance)


def drf_comes_next(serializer: Any) -> bool:
    """Whether, after djox's, the next `to_representation()` is DRF's (and its list of fields too)."""
    # `super(FastRepresentation, serializer)` looks methods up after `FastRepresentation`.
    next_method = super(FastRepresentation, serializer).to_representation
    return next_method.__func__ is DRF_TO_REPRESENTATION and type(serializer)._readable_fields is DRF_READABLE_FIELDS


def represents_like_drf(serializer: Any) -> bool:
    """Whether a plan gives what calling `serializer.to_representation()` would give."""
    if "to_representation" in serializer.__dict__:
        return False
    method = type(serializer).to_representation
    if method is FastRepresentation.to_representation:
        return drf_comes_next(serializer)
    return method is DRF_TO_REPRESENTATION and type(serializer)._readable_fields is DRF_READABLE_FIELDS


def is_worth_a_plan(serializer: Any) -> bool:
    """Whether `serializer`, about to represent one more object, has had enough of them for a plan."""
    if "_djox_plan" in serializer.__dict__:
        return True
    objects_seen = serializer.__dict__.get("_djox_objects_seen", 0) + 1
    serializer._djox_objects_seen = objects_seen
    return bool(objects_seen >= FEWEST_OBJECTS_FOR_A_PLAN)


def plan_for(serializer: Any) -> _core.SerializerPlan:
    """The plan of `serializer`, made the first time it is needed."""
    readable_fields = list(serializer._readable_fields)
    kept = serializer.__dict__.get("_djox_plan")
    if kept is not None:
        made_after_changes, planned_fields, plan = kept
        # A `to_representation()` of yours may add or remove fields between two objects.
        if made_after_changes == settings_changes and planned_fields == readable_fields:
            return plan  # type: ignore[no-any-return]
    plan = make_plan(serializer, readable_fields)
    serializer._djox_plan = (settings_changes, readable_fields, plan)
    return plan


def make_plan(serializer: Any, readable_fields: list[Any]) -> _core.SerializerPlan:
    """A new plan, with the kind of each of `readable_fields`."""
    descriptions = []
    for field in readable_fields:
        kind = kind_of(serializer, field)
        descriptions.append((field.field_name, field, field.source_attrs, kind))
    return _core.SerializerPlan(descriptions)


def is_drfs_method(field: Any, name: str) -> bool:
    """Whether `field.name` is still the method DRF wrote: not replaced on the object or the class."""
    if name in field.__dict__:
        return False
    return str(getattr(type(field), name).__module__).startswith("rest_framework.")


def kind_of(serializer: Any, field: Any) -> Kind:
    """How Rust represents `field` of `serializer`."""
    if not is_drfs_method(field, "get_attribute"):
        return ASK
    if isinstance(field, serializers.BaseSerializer):
        return kind_of_nested(field)
    if not is_drfs_method(field, "to_representation"):
        return ASK

    # `type(field)`, not `isinstance()`: a subclass may behave differently.
    field_class = type(field)
    if field_class in KINDS_BY_CLASS:
        return (KINDS_BY_CLASS[field_class],)
    # `BigIntegerField` is new in DRF 3.17, so it may not exist.
    if field_class is getattr(fields, "BigIntegerField", None):
        # Its method calls `IntegerField`'s, so that one must be DRF's too.
        if not fields.IntegerField.to_representation.__module__.startswith("rest_framework."):
            return ASK
        as_text = getattr(field, "coerce_to_string", api_settings.COERCE_BIGINT_TO_STRING)
        return ("text",) if as_text else ("integer",)
    if field_class is fields.UUIDField:
        return ("text",) if field.uuid_format == "hex_verbose" else ASK
    if field_class is fields.ChoiceField:
        return ("choice", field.choice_strings_to_values)
    if field_class is fields.DecimalField:
        return kind_of_decimal(field)
    if field_class is fields.DateTimeField:
        if not (is_drfs_method(field, "enforce_timezone") and is_drfs_method(field, "default_timezone")):
            return ASK
        return ("datetime",) if is_iso_8601(field, api_settings.DATETIME_FORMAT) else ASK
    if field_class is fields.DateField:
        return ("date",) if is_iso_8601(field, api_settings.DATE_FORMAT) else ASK
    if field_class is fields.TimeField:
        return ("time",) if is_iso_8601(field, api_settings.TIME_FORMAT) else ASK
    if field_class is relations.PrimaryKeyRelatedField:
        return kind_of_primary_key(serializer, field)
    return ASK


def is_iso_8601(field: Any, default_format: object) -> bool:
    """Whether a date or time field writes ISO 8601, DRF's default."""
    output_format = getattr(field, "format", default_format)
    return isinstance(output_format, str) and output_format.lower() == "iso-8601"


def kind_of_decimal(field: Any) -> Kind:
    """A `DecimalField`: rounded to its places, then written as text unless told otherwise."""
    as_text = bool(getattr(field, "coerce_to_string", api_settings.COERCE_DECIMAL_TO_STRING))
    # Localized numbers and `normalize_output` are rare: DRF's field does them.
    if field.decimal_places is None or (as_text and field.localize) or getattr(field, "normalize_output", False):
        return ASK
    if not is_drfs_method(field, "quantize"):
        return ASK
    smallest_step = decimal.Decimal(".1") ** field.decimal_places
    return ("decimal", smallest_step, field.rounding, field.max_digits, as_text)


def kind_of_primary_key(serializer: Any, field: Any) -> Kind:
    """A foreign key shown as its primary key: read from the object, without loading the related one.

    Only for the usual case, a `ModelSerializer` and a `ForeignKey` of its
    model, where Django keeps the key in the object as `author_id`.
    """
    model = getattr(getattr(serializer, "Meta", None), "model", None)
    if model is None or field.pk_field is not None or len(field.source_attrs) != 1:
        return ASK
    if not is_drfs_method(field, "use_pk_only_optimization"):
        return ASK
    # DRF reads the key with the model's `serializable_value()`.
    if model.serializable_value is not models.Model.serializable_value:
        return ASK
    if model.__getattribute__ is not object.__getattribute__:
        return ASK
    for model_field in model._meta.fields:
        if field.source_attrs[0] not in (model_field.name, model_field.attname):
            continue
        # `getattr_static` gives the class attribute itself, without running it.
        class_attribute = inspect.getattr_static(model, model_field.attname)
        if type(class_attribute) is not ForeignKeyDeferredAttribute:
            return ASK
        return ("primary_key", model, model_field.attname)
    return ASK


def kind_of_nested(field: Any) -> Kind:
    """A serializer used as a field, one object or a list of them (`many=True`)."""
    many = isinstance(field, serializers.ListSerializer)
    serializer: Any = field
    if many:
        list_method = type(field).to_representation
        # djox's `ListSerializer` (in `__init__.py`, which imports this module) does what DRF's does.
        is_known = list_method is DRF_LIST_TO_REPRESENTATION or list_method.__module__ == "djox.rest_framework"
        if "to_representation" in field.__dict__ or not is_known:
            return ASK
        serializer = field.child
    if not represents_like_drf(serializer):
        return ASK
    # The nested plan is made when the first nested object shows up: a
    # serializer that nests itself (a tree) would otherwise never end.
    # `partial` is a function with its argument filled in, to call later.
    return ("nested_many" if many else "nested", functools.partial(plan_for, serializer))
