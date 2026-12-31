"""Django settings for running Django's own tests with `runtests.py` (see `django_lts_tests.py`).

The same settings serve both runs: on djox's ENGINE, and, with
`DJOX_LTS_BASELINE=1`, on Django's own SQLite ENGINE without djox, to tell
djox's failures from the ones Django has by itself.
"""

import os
import tempfile
from pathlib import Path

BASELINE = os.environ.get("DJOX_LTS_BASELINE") == "1"
ENGINE = "django.db.backends.sqlite3" if BASELINE else "djox.backends.sqlite3"


def database(file_name: str) -> dict[str, object]:
    """A database whose test database is a real file in TMPDIR (Django's default is in memory)."""
    path = str(Path(tempfile.gettempdir()) / file_name)
    return {"ENGINE": ENGINE, "NAME": path, "TEST": {"NAME": path + ".test"}}


# `runtests.py` makes a new TMPDIR for each process, so parallel parts don't share files.
DATABASES = {"default": database("default.sqlite3"), "other": database("other.sqlite3")}

# The models djox switches over (the runner checks it did). Like
# `tests/settings.py`: every app but `backends`, `transactions` and
# `db_functions`. `async` is here too, so Django's models are not edited.
DJOX_MODELS = [
    "auth",
    "aggregation",
    "aggregation_regress",
    "annotations",
    "async",
    "basic",
    "bulk_create",
    "custom_managers",
    "dates",
    "datetimes",
    "defer",
    "delete",
    "expressions",
    "expressions_case",
    "from_db_value",
    "get_earliest_or_latest",
    "get_or_create",
    "lookup",
    "many_to_many",
    "many_to_one",
    "null_queries",
    "or_lookups",
    "ordering",
    "prefetch_related",
    "queries",
    "reverse_lookup",
    "select_related",
    "select_related_onetoone",
    "select_related_regress",
    "update",
    "update_only_fields",
]

# As in Django's `tests/test_sqlite.py`.
SECRET_KEY = "django_tests_secret_key"
PASSWORD_HASHERS = ["django.contrib.auth.hashers.MD5PasswordHasher"]
DEFAULT_AUTO_FIELD = "django.db.models.AutoField"
USE_TZ = False

TEST_RUNNER = "djox_lts_runner.Runner"
