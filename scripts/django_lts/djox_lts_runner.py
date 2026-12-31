"""Django's test runner, which also checks djox is in use and writes down each test's outcome.

`django_lts_tests.py` copies this file next to Django's `runtests.py`. The
outcomes go to the JSON file `DJOX_LTS_RESULTS` names, one per test id (like
`basic.tests.ModelTest.test_eq`).
"""

# ruff: noqa: N802  (unittest names its methods `startTest`, `addSuccess`...)

import faulthandler
import json
import os
import sys
import traceback
import unittest
from pathlib import Path
from typing import Any, ClassVar

from django.apps import apps
from django.conf import settings
from django.db import connections
from django.test.runner import DiscoverRunner

# A test that takes this long is stuck (a deadlock): print where and stop.
SECONDS_PER_TEST = 120

# When a test has several results (subtests), the worst one counts.
RANK = {"passed": 0, "skipped": 1, "expected_failure": 2, "unexpected_success": 3, "failed": 4}


class RecordingResult(unittest.TextTestResult):
    """unittest's result, keeping `outcomes` and the key line of each failure."""

    # `ClassVar`: one dict shared by the class, read by the runner after the run.
    outcomes: ClassVar[dict[str, str]] = {}
    errors_seen: ClassVar[dict[str, str]] = {}

    def record(self, test: Any, outcome: str, error: Any = None) -> None:
        test_id = test.id()
        if RANK[outcome] >= RANK.get(self.outcomes.get(test_id, "passed"), 0):
            self.outcomes[test_id] = outcome
        if error is not None:
            # The last line of the traceback: the exception and its message.
            lines = traceback.format_exception_only(error[0], error[1])
            self.errors_seen[test_id] = "".join(lines).strip()[:600]

    def startTest(self, test: Any) -> None:
        faulthandler.dump_traceback_later(SECONDS_PER_TEST, exit=True)
        super().startTest(test)

    def stopTest(self, test: Any) -> None:
        super().stopTest(test)
        faulthandler.cancel_dump_traceback_later()

    def addSuccess(self, test: Any) -> None:
        super().addSuccess(test)
        self.record(test, "passed")

    def addFailure(self, test: Any, err: Any) -> None:
        super().addFailure(test, err)
        self.record(test, "failed", err)

    def addError(self, test: Any, err: Any) -> None:
        super().addError(test, err)
        self.record(test, "failed", err)

    def addSubTest(self, test: Any, subtest: Any, err: Any) -> None:
        super().addSubTest(test, subtest, err)
        if err is not None:
            self.record(test, "failed", err)

    def addSkip(self, test: Any, reason: str) -> None:
        super().addSkip(test, reason)
        # A skipped subtest is noted on the test it belongs to.
        self.record(getattr(test, "test_case", test), "skipped")

    def addExpectedFailure(self, test: Any, err: Any) -> None:
        super().addExpectedFailure(test, err)
        self.record(test, "expected_failure")

    def addUnexpectedSuccess(self, test: Any) -> None:
        super().addUnexpectedSuccess(test)
        self.record(test, "unexpected_success")


class Runner(DiscoverRunner):
    """`DiscoverRunner`, recording outcomes."""

    def get_resultclass(self) -> type[unittest.TextTestResult]:
        return RecordingResult

    def setup_databases(self, **kwargs: Any) -> Any:
        old_config = super().setup_databases(**kwargs)
        check_engine()
        return old_config

    def run_suite(self, suite: unittest.TestSuite, **kwargs: Any) -> Any:
        result = super().run_suite(suite, **kwargs)
        data = {"outcomes": RecordingResult.outcomes, "errors": RecordingResult.errors_seen}
        Path(os.environ["DJOX_LTS_RESULTS"]).write_text(json.dumps(data))
        return result


def check_engine() -> None:
    """Stop unless this run uses what it says it uses: djox, or (baseline) no djox at all."""
    if os.environ.get("DJOX_LTS_BASELINE") == "1":
        if "djox" in sys.modules:
            raise SystemExit("The baseline run imported djox.")
        return

    import djox

    for alias in connections:
        connection = connections[alias]
        connection.ensure_connection()
        if type(connection.connection) is not djox.Connection:
            raise SystemExit(f"Database {alias!r} is not on a djox.Connection: {type(connection.connection)}")

    checked = 0
    for model in apps.get_models():
        if model._meta.app_label not in settings.DJOX_MODELS or model._meta.swapped:
            continue
        for manager in model._meta.managers:
            # `_queryset_class` rather than `all()`: a manager's `get_queryset()` may need a request or filter.
            queryset_class = manager._queryset_class  # type: ignore[attr-defined]  # Django's
            if not issubclass(queryset_class, djox.QuerySet):
                raise SystemExit(f"{model._meta.label}.{manager.name} doesn't make djox.QuerySets.")
            checked += 1
    print(f"djox is in use: {checked} managers make djox.QuerySets.", flush=True)
