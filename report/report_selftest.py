"""The report's number format: three significant figures, never exponent form, at every unit
edge. Run from the repository root (python3 -I report/report_selftest.py). Prints one verdict
line; exit 1 if any case reads wrong.
"""
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import report  # noqa: E402

KIB, MIB = 1 << 10, 1 << 20
CASES = [
    # (value, unit, expected)
    (0, report.TIME, "0 ns"),
    (999, report.TIME, "999 ns"),
    (999.4, report.TIME, "999 ns"),
    (999.5, report.TIME, "1 µs"),
    (1000, report.TIME, "1 µs"),
    (999_499, report.TIME, "999 µs"),
    (999_500, report.TIME, "1 ms"),
    (999_999, report.TIME, "1 ms"),
    (1_000_000, report.TIME, "1 ms"),
    (999_600_000, report.TIME, "1 s"),
    (1_500_000_000, report.TIME, "1.5 s"),
    (999_400_000_000, report.TIME, "999 s"),
    (999_600_000_000, report.TIME, "1000 s"),
    (1_234_567_000_000, report.TIME, "1235 s"),
    (0, report.SIZE, "0 B"),
    (999, report.SIZE, "999 B"),
    (1000, report.SIZE, "0.977 KiB"),
    (1023, report.SIZE, "0.999 KiB"),
    (KIB, report.SIZE, "1 KiB"),
    (999.4 * KIB, report.SIZE, "999 KiB"),
    (999.6 * KIB, report.SIZE, "0.976 MiB"),
    (1033 * KIB, report.SIZE, "1.01 MiB"),
    (MIB - 1, report.SIZE, "1 MiB"),
    (MIB, report.SIZE, "1 MiB"),
    (12.3 * MIB, report.SIZE, "12.3 MiB"),
    (999.6 * MIB, report.SIZE, "1000 MiB"),
    (4321 * MIB, report.SIZE, "4321 MiB"),
]


def main():
    bad = []
    for value, unit, want in CASES:
        got = report.show(value, unit)
        if got != want or "e" in got.split()[0]:
            bad.append(f"show({value!r}, {unit!r}) = {got!r}, wanted {want!r}")
    # every value near a power of ten or a unit edge, swept: never exponent form
    for unit, edges in ((report.TIME, [10**k for k in range(13)]), (report.SIZE, [KIB**k * 10**j for k in range(3) for j in range(5)])):
        for edge in edges:
            for f in (0.9994, 0.9995, 0.9996, 0.99999, 1, 1.0001):
                text = report.show(edge * f, unit).split()[0]
                if "e" in text or "E" in text:
                    bad.append(f"show({edge * f!r}, {unit!r}) printed {text!r}")
    for line in bad:
        print(f"  {line}")
    print(f"=== report selftest: {len(CASES)} cases and the edge sweep, {len(bad)} wrong: {'ok' if not bad else 'FAIL'}")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
