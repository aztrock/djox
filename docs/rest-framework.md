# Django REST framework

djox makes reading with DRF serializers faster. Change the import:

```python
from djox.rest_framework import ModelSerializer  # was: rest_framework.serializers
from rest_framework import serializers


class AuthorSerializer(ModelSerializer):
    class Meta:
        model = Author
        fields = ["id", "name"]


class BookSerializer(ModelSerializer):
    author = AuthorSerializer()
    summary = serializers.SerializerMethodField()

    class Meta:
        model = Book
        fields = ["id", "title", "price", "published", "author", "summary"]

    def get_summary(self, book):
        return f"{book.title} by {book.author.name}"
```

- `serializer.data` is the same as DRF's: same keys, values, types and errors.
- Use `ModelSerializer` or `Serializer`; `many=True` works as usual.
- Fields, views, validation and saving are DRF's: only reading is different.
- DRF 3.15 or later. djox doesn't install it for you.

## What runs in Rust

- Number, text, boolean and `ReadOnlyField`s.
- `DecimalField`, and dates and times written as ISO 8601 (DRF's default).
- `ChoiceField`, `UUIDField`, and a `ForeignKey` shown as its primary key.
- Nested serializers, one or `many=True`.
- A `source` that is an attribute or a dotted path of attributes.

Everything else calls the DRF field, as before, for that field only:
`SerializerMethodField`, your own field classes, methods you override,
methods as `source`, other date formats. So one such field doesn't slow down
the rest.

## How much faster

A list of 50 books with 8 fields and a nested author, `serializer.data` alone
(one machine, only a guide):

| Serializer | DRF | djox |
|---|---:|---:|
| Plain fields | 990 µs | 400 µs |
| With one `SerializerMethodField` | 1070 µs | 460 µs |

About half of djox's time is DRF building the serializer's fields, which djox
doesn't change.

- **With one or two objects, djox does what DRF does**, in about the same time:
  preparing Rust's work pays off from the third.
- **A serializer built for each object** (`ChildSerializer(book.reviews.all(),
  many=True).data` in a method field) builds its fields each time, and that is
  most of its cost. Declare it as a field, `reviews = ChildSerializer(many=True)`,
  and they are built once.

## Where it can differ

These only show in unusual code:

- A property that raises `AttributeError` or `KeyError` runs twice: djox then
  asks DRF's field, which reads it again.
- The fields and the time zone are looked at once per list. If a method field
  changes them halfway through a list, djox doesn't notice.
  A `to_representation()` of yours that changes fields is noticed.
