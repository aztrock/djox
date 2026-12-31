"""A program that ends while djox's threads are still using Python."""

import subprocess
import sys
from pathlib import Path

PROGRAM = """
import asyncio, sys, time
import djox

def slow():
    print("started", flush=True)
    for _ in range(600):
        time.sleep(0.0005)  # lets the GIL go and needs it again: some time, with Python already shutting down
    return 1

async def main():
    database = djox.Database.sqlite(
        sys.argv[1], prepare=lambda connection: connection.create_function("slow", 0, slow), quick_read_limit=0
    )
    answer = database.fetch_all("SELECT slow()")
    await asyncio.sleep(0.1)
    return answer, database  # nobody waits for the answer

kept = asyncio.run(main())
"""


def test_a_program_ends_well_with_a_query_on_its_way(tmp_path: Path) -> None:
    finished = subprocess.run(
        [sys.executable, "-c", PROGRAM, str(tmp_path / "app.sqlite3")],
        capture_output=True,
        text=True,
        timeout=20,
        check=False,
    )

    assert finished.stdout == "started\n"
    assert (finished.returncode, finished.stderr) == (0, "")
