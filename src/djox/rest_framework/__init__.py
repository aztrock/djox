"""Django REST framework serializers that read faster: change the import.

```python
from djox.rest_framework import ModelSerializer
```

`ModelSerializer`, `Serializer` and `ListSerializer` are DRF's own classes,
subclassed. Only `to_representation()` (objects to dicts, what `.data` runs
when reading) is different: Rust does it, following a plan of each field
(`_plan.py`). Validating and saving stay DRF's.

DRF is not one of djox's dependencies: only this package imports it.
"""

import itertools
from collections.abc import Iterable
from typing import Any, TypeVar

from django.db import models
from rest_framework import serializers

from djox.rest_framework import _plan
from djox.rest_framework._plan import FastRepresentation, plan_for, represents_like_drf

__all__ = ["ListSerializer", "ModelSerializer", "Serializer"]

# For type checkers: `ModelSerializer[Book]`, as with django-stubs' DRF types.
SerializedModel = TypeVar("SerializedModel", bound=models.Model)


class ListSerializer(serializers.ListSerializer[Any]):
    """What `many=True` makes for djox's serializers: the whole list is represented in Rust."""

    def to_representation(self, data: Any) -> list[Any]:
        """One dict per object of `data` (a list, a `QuerySet` or a related manager)."""
        child: Any = self.child
        if not (isinstance(child, FastRepresentation) and represents_like_drf(child)):
            # A child with its own `to_representation()`: DRF calls it for each object.
            return super().to_representation(data)
        # A related manager, like `author.books`, gives its `QuerySet` first, as in DRF.
        objects: Iterable[Any] = data.all() if isinstance(data, models.manager.BaseManager) else data
        # Only the first few are taken, to know if there are enough for a plan:
        # `queryset.iterator()` must not end up whole in memory.
        remaining = iter(objects)
        first_objects = list(itertools.islice(remaining, _plan.FEWEST_OBJECTS_FOR_A_PLAN))
        if len(first_objects) < _plan.FEWEST_OBJECTS_FOR_A_PLAN:
            return super().to_representation(first_objects)
        return plan_for(child).represent_many(itertools.chain(first_objects, remaining))


class UsesDjoxListSerializer:
    """Makes `Serializer(objects, many=True)` build djox's `ListSerializer`."""

    @classmethod
    def many_init(cls, *args: Any, **kwargs: Any) -> Any:
        """DRF's `many_init()`, with its list serializer switched to djox's."""
        list_serializer = super().many_init(*args, **kwargs)  # type: ignore[misc]  # the serializer class has it
        # Only DRF's own class: a `Meta.list_serializer_class` of yours stays.
        if type(list_serializer) is serializers.ListSerializer:
            # Changing an object's class keeps its attributes, so DRF's
            # arguments to the list serializer don't have to be repeated here.
            list_serializer.__class__ = ListSerializer
        return list_serializer


class Serializer(UsesDjoxListSerializer, FastRepresentation, serializers.Serializer[Any]):
    """DRF's `Serializer`, reading in Rust."""


class ModelSerializer(UsesDjoxListSerializer, FastRepresentation, serializers.ModelSerializer[SerializedModel]):
    """DRF's `ModelSerializer`, reading in Rust."""
