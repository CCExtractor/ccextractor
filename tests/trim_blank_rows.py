"""Run with python3 tests/trim_blank_rows.py path/to/ccextractor."""

import subprocess
import sys
import tempfile
from pathlib import Path


def extract(directory, rows, fmt, flags):
    source = directory / "input.scc"
    output = directory / "output.txt"
    source.write_text(
        "Scenarist_SCC V1.0\n\n"
        f"00:00:01:00\t9420 9420 94ae 94ae {rows} 942f 942f\n\n"
        "00:00:03:00\t942c 942c\n\n"
    )
    subprocess.run(
        [sys.argv[1], source, "--trim", *flags, f"--out={fmt}", "-quiet", "-o", output],
        check=True,
    )
    return output.read_bytes()


with tempfile.TemporaryDirectory() as tmp:
    directory = Path(tmp)
    # A space-only row immediately above "HI" must not change the cue.
    text = "9470 9470 4849"
    failures = []
    for fmt in ("srt", "ssa", "sami"):
        for flags in ([], ["--autodash"]):
            expected = extract(directory, text, fmt, flags)
            actual = extract(directory, "94d0 94d0 2020 2020 " + text, fmt, flags)
            if b"HI" not in expected or actual != expected:
                failures.append(f"{fmt} {flags}: HI={b'HI' in actual}, NUL={0 in actual}")
    if failures:
        sys.exit("\n".join(failures))
