"""Turn one run's raw rows into its verdict and its results page.

    python3 report/report.py RUN_DIR [--expect key=value ...]

RUN_DIR holds rows.csv, machine-start.txt and machine-end.txt (tools/run_matrix.sh). The
script prints one verdict line per check and writes RUN_DIR/results.html, a static page built
from the rows alone: the method, the tables, the machine line, and links to the raw files.

A run is VALID only if: every --expect setting matches the machine's own readings at the
start and at the end; the machine was quiet when timing started (its 1-minute load below
0.5, or all its CPUs busy for at most 2% of the 60 s before, as tools/settle.sh recorded in
machine-start.txt); the CPUs the cells did not run on were busy for at most 2% of the run
(from the kernel's own tick counts, read at the start and at the end); no thermal throttling was counted during it; and for every library the cell measured twice per
round agrees with itself within 2% on its median and within 5% in every single round. An invalid run
still gets a page, marked invalid at the top, so nobody mistakes it for a result.
"""
import csv
import html
import statistics
import sys
from collections import defaultdict
from pathlib import Path

AGREE = 0.02
AGREE_ROUND = 0.05
OTHER_BUSY = 0.02
# quiet at the start (tools/settle.sh waits for the same): the 1-minute load below this, or
# all CPUs busy for at most START_BUSY of the 60 s before timing starts
START_LOAD = 0.5
START_BUSY = 0.02
TIME = "ns"
# a timed step's figure and the row that holds its pass count
PASSES = {"apply_all_ns": "apply_all_repeats", "save_ns": "save_repeats", "open_read_edit_ns": "open_repeats"}
SIZE = "bytes"
# what a cell a row does not run prints: the words libraries.tsv ends that row's description
# with (the harness's SINGLE_AUTHOR_ONLY; a harness test checks that the two agree)
NOT_RUN = "single author only"
# (title, metric, unit, note); "with records" figures are assembled below
SINGLE = [
    ("Replay all edits", "apply_all_ns", TIME, ""),
    ("One edit, median", "edit_p50_ns", TIME, ""),
    ("One edit, 95th percentile", "edit_p95_ns", TIME, ""),
    ("One edit, 99th percentile", "edit_p99_ns", TIME, ""),
    ("One edit, slowest", "edit_max_ns", TIME, ""),
    ("Save", "save_ns", TIME, ""),
    ("Open, read all, one edit", "open_read_edit_ns", TIME, ""),
    ("Saved size", "saved_with_records", SIZE, "document and its change records"),
    ("Memory after replay", "replay_live_bytes", SIZE, "document and its change records"),
    ("Memory, peak during replay", "replay_peak_bytes", SIZE, ""),
    ("Memory after open", "open_live_bytes", SIZE, ""),
    ("Extra: saved size, document alone", "saved_bytes", SIZE, "differs only where a library leaves records to its host"),
    ("Extra: memory after replay, document alone", "replay_live_doc_bytes", SIZE, "differs only where a library leaves records to its host"),
]
SEVERAL = [
    ("The authors' own edits", "local_apply_ns", TIME, "all rounds together"),
    ("Exchanges", "merge_ns", TIME, "every 100 edits each; all rounds together"),
    ("Saved size", "saved_with_records", SIZE, "document and its change records"),
    ("Extra: saved size, document alone", "saved_bytes", SIZE, ""),
]
# a several-author cell with no "exchanges" row (each author makes all their edits, then one
# merge at the end): the same rows, with the edits and the exchange labelled as they ran
MERGED_ONCE_NOTES = {"local_apply_ns": "all of them, before the one exchange", "merge_ns": "once, after all edits"}
MERGED_ONCE = [(name, metric, unit, MERGED_ONCE_NOTES.get(metric, note)) for name, metric, unit, note in SEVERAL]


def read_machine(path):
    out = {}
    for line in path.read_text().splitlines():
        key, _, value = line.partition("=")
        out[key] = value
    return out


def read_rows(path):
    """{(workload, edits, library): {metric: {run: value}}}, the library order, versions."""
    cells = defaultdict(lambda: defaultdict(dict))
    order, versions = [], {}
    with path.open(newline="") as f:
        for row in csv.DictReader(f):
            lib = row["library"]
            if lib not in versions:
                order.append(lib)
                versions[lib] = row["version"]
            cells[(row["workload"], int(row["edits"]), lib)][row["metric"]][row["run"]] = int(row["value"])
    return cells, order, versions


def measured(by_run, again=False):
    """The values of the measured rounds: runs "1".."N", or the repeats "1a".."Na"."""
    return [v for run, v in by_run.items() if run != "warm" and run.endswith("a") == again]


def with_records(metrics):
    """saved_bytes + host_record_bytes - the bytes both contain (counted once), per run."""
    out = {}
    for run, saved in metrics.get("saved_bytes", {}).items():
        records = metrics.get("host_record_bytes", {}).get(run, 0)
        both = metrics.get("host_bytes_also_in_save", {}).get(run, 0)
        out[run] = saved + records - both
    return out


def show(value, unit):
    """A figure in the largest unit it reaches, to three significant figures, never in exponent
    form. A value that rounds to 1000 of its unit is shown in the next unit up (999.7 µs is
    "1 ms", 1023.9 KiB is "1 MiB"); in the largest unit, 1000 or more is shown whole."""
    units = ((1e9, "s"), (1e6, "ms"), (1e3, "µs"), (1, "ns")) if unit == TIME else ((1 << 20, "MiB"), (1 << 10, "KiB"), (1, "B"))
    i = next((i for i, (size, _) in enumerate(units) if value >= size), len(units) - 1)
    size, name = units[i]
    text = f"{value / size:.3g}"
    if float(text) >= 1000:
        if i == 0:
            text = f"{value / size:.0f}"
        else:
            size, name = units[i - 1]
            text = f"{value / size:.3g}"
    return f"{text} {name}"


def figure(values, unit):
    if not values:
        return "not measured"
    return f"{show(statistics.median(values), unit)} <small>({show(min(values), unit)} to {show(max(values), unit)})</small>"


def ticks(machine):
    """{cpu: (busy, total)} from a machine file's cpu_ticks line, or {} when it has none."""
    try:
        return {c: (int(b), int(t)) for c, b, t in (item.split(":") for item in machine.get("cpu_ticks", "").split())}
    except ValueError:
        return {}


def other_busy(start, end):
    """(ok, detail): how busy the CPUs were that the cells were not pinned to, over the whole run."""
    a, b, pinned = ticks(start), ticks(end), end.get("pinned_cpu", "")
    others = [c for c in b if c != pinned and c in a]
    if not pinned or not others or pinned not in b:
        return False, "not measured in this run"
    busy = sum(b[c][0] - a[c][0] for c in others)
    total = sum(b[c][1] - a[c][1] for c in others)
    if total <= 0:
        return False, "not measured in this run"
    return busy / total <= OTHER_BUSY, f"{len(others)} CPUs busy for {100 * busy / total:.2f}% of the run (limit {100 * OTHER_BUSY:.0f}%); cells pinned to CPU {pinned}"


def quiet_start(start):
    """(ok, detail): whether the machine was quiet when timing started, from the start file."""
    def number(key):
        try:
            return float(start.get(key, ""))
        except ValueError:
            return None

    load, busy, waited = number("settle_load_1min"), number("settle_idle_busy_pct"), start.get("settle_waited_s")
    if load is None and busy is None:
        return False, "not measured in this run"
    by_load = load is not None and load < START_LOAD
    by_ticks = busy is not None and busy <= 100 * START_BUSY
    seen = f"1-minute load {start.get('settle_load_1min')} (limit below {START_LOAD})"
    if busy is not None:
        seen += f", all CPUs busy for {busy:.2f}% of the 60 s before (limit {100 * START_BUSY:.0f}%)"
    return by_load or by_ticks, f"{seen}; waited {waited} s"


def checks(run_dir, cells, order, expect):
    """[(name, ok, detail)]"""
    start = read_machine(run_dir / "machine-start.txt")
    end = read_machine(run_dir / "machine-end.txt")
    out = []
    for key, want in expect.items():
        got = (start.get(key), end.get(key))
        out.append((f"setting {key}", got == (want, want), f"wanted {want}, read {got[0]} at the start and {got[1]} at the end"))
    out.append(("machine quiet when timing started",) + quiet_start(start))
    out.append(("other CPUs idle during the run",) + other_busy(start, end))
    throttled = int(end.get("throttle_count", 0) or 0) - int(start.get("throttle_count", 0) or 0)
    out.append(("no thermal throttling", throttled == 0, f"{throttled} events counted during the run"))
    for lib in order:
        pairs = [m["apply_all_ns"] for (w, _, l), m in cells.items() if l == lib and w == "random-edits" and measured(m.get("apply_all_ns", {}), True)]
        if not pairs:
            out.append((f"{lib} agrees with itself", False, "the repeated cell was not measured"))
            continue
        first, again = statistics.median(measured(pairs[0])), statistics.median(measured(pairs[0], True))
        apart = abs(first - again) / max(first, again)
        out.append((f"{lib} agrees with itself", apart <= AGREE, f"medians {first:.0f} and {again:.0f} ns, {apart:.1%} apart (limit {AGREE:.0%})"))
        rounds = [abs(v - pairs[0][run + "a"]) / max(v, pairs[0][run + "a"]) for run, v in pairs[0].items() if run + "a" in pairs[0]]
        worst = max(rounds, default=1.0)
        out.append((f"{lib} agrees with itself in every round", worst <= AGREE_ROUND, f"worst round {worst:.1%} apart (limit {AGREE_ROUND:.0%})"))
    return out, start


def passes(metrics, metric):
    """For a timed step: its pass count and what those passes took together in the median round."""
    counts = measured(metrics.get(PASSES.get(metric, ""), {}))
    values = measured(metrics.get(metric, {}))
    if not counts or not values:
        return ""
    count = int(statistics.median(counts))
    if count == 1:
        return "<br><small>1 pass</small>"
    return f"<br><small>{count:,} passes, {show(statistics.median(values) * count, TIME)} together</small>"


def table(title, cells, key, order, layout, notrun=frozenset()):
    workload, edits = key
    head = "".join(f"<th>{html.escape(lib)}</th>" for lib in order)
    body = []
    for name, metric, unit, note in layout:
        tds = []
        for lib in order:
            metrics = cells.get((workload, edits, lib), {})
            by_run = with_records(metrics) if metric == "saved_with_records" else metrics.get(metric, {})
            if (lib, workload, edits) in notrun:
                tds.append(f"<td>not run ({html.escape(NOT_RUN)})</td>")
                continue
            tds.append(f"<td>{figure(measured(by_run), unit)}{passes(metrics, metric)}</td>")
        label = html.escape(name) + (f"<br><small>{html.escape(note)}</small>" if note else "")
        body.append(f"<tr><th>{label}</th>{''.join(tds)}</tr>")
    return f"<h3>{html.escape(title)}</h3><table><tr><th></th>{head}</tr>{''.join(body)}</table>"


def page(run_dir, cells, order, versions, verdicts, machine, valid):
    keys = sorted({(w, e) for (w, e, _) in cells})
    parts = []
    skipped = run_dir / "notrun.tsv"
    notrun = set()
    if skipped.exists():
        for line in skipped.read_text().splitlines():
            lib, workload, edits = line.split("\t")
            notrun.add((lib, workload, int(edits)))
    for workload, edits in keys:
        several = any("merge_ns" in cells.get((workload, edits, lib), {}) for lib in order)
        exchanging = any("exchanges" in cells.get((workload, edits, lib), {}) for lib in order)
        layout = (SEVERAL if exchanging else MERGED_ONCE) if several else SINGLE
        size = "the whole trace" if workload == "automerge-paper" else f"{edits:,} edits"
        parts.append(table(f"{workload}, {size}", cells, (workload, edits), order, layout, notrun))
    libs = "".join(f"<li>{html.escape(lib)} {html.escape(versions[lib])}</li>" for lib in order)
    described = run_dir / "libraries.tsv"
    if described.exists():
        rows = [line.split("\t") for line in described.read_text().splitlines() if line.count("\t") == 3]
        body = "".join(
            f"<tr><th>{html.escape(n)} {html.escape(v)}</th><td>{html.escape(c)}</td><td>{html.escape(r)}</td></tr>" for n, v, c, r in rows
        )
        libs = (
            "<table class='words'><tr><th></th><th>how this row ran</th><th>what its document keeps</th></tr>"
            f"{body}</table>"
            "<p>Memory and saved size are only like for like between rows that keep the same things; read them with this table.</p>"
        )
    else:
        libs = f"<ul>{libs}</ul>"
    checks_html = "".join(f"<li>{'passed' if ok else '<b>FAILED</b>'}: {html.escape(name)} ({html.escape(detail)})</li>" for name, ok, detail in verdicts)
    machine_line = ", ".join(f"{html.escape(k)} {html.escape(v)}" for k, v in machine.items() if k not in ("load_1min", "throttle_count", "cpu_ticks", "pinned_cpu") and not k.startswith("settle_"))
    banner = "" if valid else '<p class="bad"><b>This run is NOT VALID and is not a result.</b> At least one check below failed.</p>'
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Text CRDT benchmark</title>
<style>
body {{ font: 16px/1.5 system-ui, sans-serif; max-width: 72rem; margin: 2rem auto; padding: 0 1rem; color: #1b1b1b; background: #fff; }}
table {{ border-collapse: collapse; margin: 0.5rem 0 2rem; display: block; overflow-x: auto; }}
th, td {{ border: 1px solid #c8c8c8; padding: 0.35rem 0.6rem; text-align: right; vertical-align: top; }}
tr > th:first-child {{ text-align: left; }}
table.words td {{ text-align: left; max-width: 32rem; }}
small {{ color: #555; }}
.bad {{ border: 2px solid #b00020; padding: 0.6rem; }}
@media (prefers-color-scheme: dark) {{ body {{ color: #e8e8e8; background: #161616; }} th, td {{ border-color: #555; }} small {{ color: #aaa; }} }}
</style></head><body>
<h1>Text CRDT benchmark</h1>
{banner}
<h2>Method</h2>
<p>One workload is real editing: the keystroke history of the paper "A Conflict-Free Replicated JSON Datatype" by
Martin Kleppmann and Alastair R. Beresford, published by Martin Kleppmann in the automerge-perf repository under the
Creative Commons Attribution 4.0 International licence, used unchanged. Every other workload is synthetic, generated
from fixed seeds. Read these tables as "this trace and these shapes", not as "real editing in general".</p>
<p>Every library replays the same edits through its documented text type with its default settings, pinned to one
published version. Before any figure is taken, each library's text is compared, byte for byte, with the harness's own
reference text, and again after a save and a load; a library whose text differed would have no figure here. On the
single-author workloads all libraries therefore ended byte-equal. On the several-author workloads libraries may order
concurrent insertions differently and all be correct, so each is checked on its own. Two authors exchange every 100
edits each; in every round each author's document must hold exactly what that author's edits make of the shared text,
both documents must agree after the exchange, and the final text must hold exactly the characters typed and not
deleted. Two several-author workloads are the exception and exchange once, after all edits: two-insert-string (one
paste each) and offline-two-random-words. There each author's document must hold exactly that author's own text
before the exchange, and after it both documents must agree and hold exactly the characters of the authors' own
texts, each author's in that author's own order. The cell named offline-two-random-words is a different case, two
long offline branches merged once at the end, and is not everyday collaboration.</p>
<p>Each figure is the median of the measured rounds, with the lowest and highest beside it. The replay, the save and
the open are each timed over about one second: a step that takes less is run several times within its process and
its figure is the mean of those passes. How many passes is settled once per cell, in the warm-up round, which repeats
the step until one second has passed; every measured round of that cell then runs exactly that count, so all rounds
do the same work (a round's passes may therefore total a little under or over one second). A step that takes more than a second runs once. The rule and the one-second floor are the same for
every library. Under each such figure the page prints the cell's pass count and what those passes took together, so a
step that ran short of a second can be seen; the counts are also in the raw rows (apply_all_repeats, save_repeats,
open_repeats). The
several-author cells run once per round and are not part of the check that compares a cell with itself; the lowest
and highest round beside each of their figures show how much they varied. Each cell ran in its own
process; libraries took turns in a rotating order; memory was measured in a separate run with a counting allocator.
Four libraries keep their editing history inside the document. kessel-crdt leaves its change records to the host,
which would usually keep them on disk. So its saved size and memory are shown with those records included, like for
like with the others, and the document alone is shown as an extra row. In the saved size the store header, which the
save and the records both contain, is counted once.</p>
<h2>Libraries</h2>{libs}
<h2>Machine</h2><p>{machine_line}</p>
<h2>Checks on this run</h2><ul>{checks_html}</ul>
<h2>Results</h2>
{''.join(parts)}
<h2>Raw data</h2>
<p><a href="rows.csv">rows.csv</a> (every round of every cell), <a href="machine-start.txt">machine-start.txt</a>,
<a href="machine-end.txt">machine-end.txt</a>, <a href="libraries.tsv">libraries.tsv</a> (how each row ran and what it keeps).</p>
</body></html>
"""


def main(argv):
    if len(argv) < 2:
        print(__doc__)
        return 2
    run_dir = Path(argv[1])
    expect = {}
    if "--expect" in argv:
        for item in argv[argv.index("--expect") + 1:]:
            key, _, value = item.partition("=")
            expect[key] = value
    cells, order, versions = read_rows(run_dir / "rows.csv")
    verdicts, machine = checks(run_dir, cells, order, expect)
    for name, ok, detail in verdicts:
        print(f"=== check {name}: {'ok' if ok else 'FAIL'} ({detail})")
    valid = all(ok for _, ok, _ in verdicts)
    (run_dir / "results.html").write_text(page(run_dir, cells, order, versions, verdicts, machine, valid))
    print(f"=== report: {len(cells)} cells, {len(order)} libraries, run {'VALID' if valid else 'NOT VALID'}; wrote {run_dir / 'results.html'}")
    return 0 if valid else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv))
