#!/usr/bin/env python3
"""Run Django 5.2's own ORM tests on djox, with Django's test runner.

    python3 scripts/django_lts_tests.py [DJANGO_SOURCE] [--baseline]

The apps are the ones ported to `tests/django_suite` (from Django 6.1), taken
unchanged from a Django 5.2 source checkout: `DJANGO_SOURCE`, or else the
release `uv.lock` has for 5.2, downloaded once. They run in an environment of
their own, with djox built from this checkout, in parallel processes.
`--baseline` runs them on Django's own SQLite ENGINE without djox instead.

Everything is kept in `~/.cache/djox/django-lts` (`DJOX_LTS_CACHE`).
"""

import argparse
import json
import os
import shutil
import subprocess
import sys
import tarfile
import tempfile
import time
import tomllib
import urllib.request
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

REPOSITORY = Path(__file__).resolve().parent.parent
FILES = REPOSITORY / "scripts" / "django_lts"
CACHE = Path(os.environ.get("DJOX_LTS_CACHE", Path.home() / ".cache" / "djox" / "django-lts"))
PROCESSES = 4
PYTHON_VERSION = "3.13"

# Apps of which only some test modules are ported; the others run whole.
# (`utils_tests` is not here: it tests `djox.utils`, under pytest, on every version.
# Nor `cache`: most of Django's tests there are of its other caches.)
LABELS = {
    "async": [
        "async.test_async_model_methods",
        "async.test_async_queryset",
        "async.test_async_related_managers",
    ],
    "backends": ["backends.tests", "backends.sqlite.tests"],
    "db_functions": [
        "db_functions.comparison",
        "db_functions.datetime",
        "db_functions.math",
        "db_functions.text",
    ],
    "lookup": ["lookup.tests"],
}


def locked_django_version() -> str:
    """The Django 5.2 release `uv.lock` has."""
    lock = tomllib.loads((REPOSITORY / "uv.lock").read_text())
    for package in lock["package"]:
        if package["name"] == "django" and package["version"].startswith("5.2."):
            return str(package["version"])
    raise SystemExit("uv.lock has no Django 5.2.")


def download_django(version: str) -> Path:
    """The source of the Django release `version`, downloaded the first time."""
    source = CACHE / f"django-{version}"
    if source.exists():
        return source
    print(f"Downloading Django {version}...", flush=True)
    with tempfile.TemporaryDirectory(dir=CACHE) as folder:
        archive = Path(folder) / "django.tar.gz"
        urllib.request.urlretrieve(f"https://github.com/django/django/archive/refs/tags/{version}.tar.gz", archive)
        # Only Django and its tests: the docs have links the "data" filter refuses.
        needed = (f"django-{version}/django/", f"django-{version}/tests/")
        with tarfile.open(archive) as tar:
            members = [member for member in tar.getmembers() if member.name.startswith(needed)]
            tar.extractall(folder, members=members, filter="data")
        (Path(folder) / f"django-{version}").rename(source)
    return source


def prepare_environment(django_version: str) -> Path:
    """A virtual environment with Django and this checkout's djox. Returns its Python."""
    environment = CACHE / "environment"
    python = environment / "bin" / "python"
    if not python.exists():
        subprocess.run(["uv", "venv", "--quiet", "--python", PYTHON_VERSION, str(environment)], check=True)
    print("Building djox...", flush=True)
    build_variables = {**os.environ, "CARGO_TARGET_DIR": str(CACHE / "cargo-target")}
    build_variables.setdefault("CARGO_BUILD_JOBS", str(PROCESSES))
    install = ["uv", "pip", "install", "--quiet", "--python", str(python)]
    install += ["--reinstall-package", "djox", "--refresh-package", "djox"]
    subprocess.run([*install, f"django=={django_version}", str(REPOSITORY)], env=build_variables, check=True)
    return python


def app_names() -> list[str]:
    """The apps ported to `tests/django_suite`."""
    folders = (REPOSITORY / "tests" / "django_suite").iterdir()
    not_run_here = ("cache", "utils_tests", "__pycache__")
    return sorted(f.name for f in folders if f.is_dir() and f.name not in not_run_here)


def build_test_folder(source: Path, folder: Path) -> None:
    """Copy Django's runner, the apps and our settings into `folder`."""
    tests = source / "tests"
    for name in ("runtests.py", "urls.py"):
        shutil.copy(tests / name, folder / name)
    for app in app_names():
        shutil.copytree(tests / app, folder / app, ignore=shutil.ignore_patterns("__pycache__"))
    for name in ("djox_lts_settings.py", "djox_lts_runner.py"):
        shutil.copy(FILES / name, folder / name)


def add_djox_app(folder: Path) -> None:
    """Put `"djox"` among the apps `runtests.py` always installs (it ignores INSTALLED_APPS)."""
    runtests = folder / "runtests.py"
    start = "ALWAYS_INSTALLED_APPS = [\n"
    text = runtests.read_text()
    if start not in text:
        raise SystemExit("runtests.py has no ALWAYS_INSTALLED_APPS list to add djox to.")
    runtests.write_text(text.replace(start, start + '    "djox",\n'))


def split_into_parts(folder: Path) -> list[list[str]]:
    """Share the test labels among the processes, the largest test files first."""
    sizes: dict[str, int] = {}
    for app in app_names():
        for label in LABELS.get(app, [app]):
            path = folder.joinpath(*label.split("."))
            files = path.rglob("*.py") if path.is_dir() else [path.with_suffix(".py")]
            sizes[label] = sum(file.stat().st_size for file in files if file.name.startswith("test"))
    parts: list[list[str]] = [[] for _ in range(PROCESSES)]
    totals = [0] * PROCESSES
    for label in sorted(sizes, key=lambda label: sizes[label], reverse=True):
        smallest = totals.index(min(totals))
        parts[smallest].append(label)
        totals[smallest] += sizes[label]
    return parts


def run_part(
    number: int, labels: list[str], python: Path, folder: Path, variables: dict[str, str]
) -> dict[str, dict[str, str]]:
    """Run one process of `runtests.py` on `labels`; returns what the runner recorded."""
    temporary = folder / f"tmp-{number}"
    temporary.mkdir()
    results = folder / f"results-{number}.json"
    log = folder / f"log-{number}.txt"
    command = [str(python), "runtests.py", "--settings=djox_lts_settings", "--parallel=1", "--noinput", *labels]
    part_variables = {**variables, "TMPDIR": str(temporary), "DJOX_LTS_RESULTS": str(results)}
    with log.open("w") as output:
        subprocess.run(command, cwd=folder, env=part_variables, stdout=output, stderr=subprocess.STDOUT, check=False)
    if not results.exists():
        print(log.read_text()[-5000:])
        raise SystemExit(f"Part {number} stopped before finishing: {' '.join(labels)}")
    return dict(json.loads(results.read_text()))


def report(outcomes: dict[str, str], errors: dict[str, str], baseline: bool) -> bool:
    """Print the counts and what is wrong. Returns whether the run is good."""
    known = {} if baseline else tomllib.loads((FILES / "known_failures.toml").read_text())["known"]
    counts = {"passed": 0, "failed": 0, "known failure": 0, "skipped": 0, "expected_failure": 0}
    new_failures = []
    fixed = []
    for test_id, outcome in sorted(outcomes.items()):
        if test_id in known and outcome == "failed":
            outcome = "known failure"
        elif test_id in known:
            fixed.append(test_id)
        if outcome in ("failed", "unexpected_success"):
            outcome = "failed"
            new_failures.append(test_id)
        counts[outcome] += 1
    fixed += sorted(set(known) - set(outcomes))

    for test_id in new_failures:
        print(f"FAILED {test_id}\n    {errors.get(test_id, 'unexpected success')}")
    for test_id in fixed:
        print(f"REMOVE from known_failures.toml (passed, was skipped or doesn't exist): {test_id}")
    print(", ".join(f"{count} {name.replace('_', ' ')}" for name, count in counts.items()))
    return not new_failures and not fixed


def main() -> None:
    """Build the test folder, run it and report."""
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("django_source", nargs="?", type=Path, help="a Django 5.2 source checkout")
    parser.add_argument("--baseline", action="store_true", help="run on Django's own ENGINE, without djox")
    parser.add_argument("--keep", action="store_true", help="keep the temporary folder, with each part's log")
    arguments = parser.parse_args()
    started = time.monotonic()

    CACHE.mkdir(parents=True, exist_ok=True)
    version = locked_django_version()
    source = arguments.django_source.resolve() if arguments.django_source else download_django(version)
    if "VERSION = (5, 2," not in (source / "django" / "__init__.py").read_text():
        raise SystemExit(f"{source} is not a Django 5.2 checkout.")
    python = prepare_environment(version)

    folder = Path(tempfile.mkdtemp(prefix="djox-django-lts-"))
    try:
        build_test_folder(source, folder)
        # Django itself comes from the same source as its tests.
        shutil.copytree(source / "django", folder / "django", ignore=shutil.ignore_patterns("__pycache__"))
        variables = {**os.environ, "PYTHONPATH": str(folder)}
        variables.pop("DJANGO_SETTINGS_MODULE", None)
        variables["DJOX_LTS_BASELINE"] = "1" if arguments.baseline else "0"
        if not arguments.baseline:
            add_djox_app(folder)

        parts = split_into_parts(folder)
        print(f"Running Django's tests in {PROCESSES} processes...", flush=True)
        outcomes: dict[str, str] = {}
        errors: dict[str, str] = {}
        # Threads here only wait: the tests run in processes of their own.
        with ThreadPoolExecutor(max_workers=PROCESSES) as pool:
            runs = [
                pool.submit(run_part, number, labels, python, folder, variables) for number, labels in enumerate(parts)
            ]
            for run in runs:
                data = run.result()
                outcomes.update(data["outcomes"])
                errors.update(data["errors"])
        good = report(outcomes, errors, arguments.baseline)
        print(f"{time.monotonic() - started:.0f} seconds")
    finally:
        if arguments.keep:
            print(f"Kept: {folder}")
        else:
            shutil.rmtree(folder)
    sys.exit(0 if good else 1)


if __name__ == "__main__":
    main()
