"""Summarize Vasyan startup logs without printing track details."""
import argparse
from collections import Counter, defaultdict
from math import ceil
from statistics import median


def summarize(lines):
    groups = defaultdict(list)
    for line in lines:
        if "[startup]" in line:
            platform = "desktop"
        elif " next=" in line and " retries=" in line:
            platform = "iOS"
        else:
            continue
        row = dict(part.split("=", 1) for part in line.split() if "=" in part)
        status = row.get("status")
        if status not in {"started", "failed", "cancelled", "unconfirmed"}:
            continue
        if not row.get("total_ms", "").isdigit():
            continue
        mode = "overlap" if row.get("overlap") == "true" else "regular"
        if row.get("next") == "true":
            mode = "next"
        sample = status, int(row["total_ms"])
        groups[platform, "all", "all"].append(sample)
        groups[platform, mode, row.get("path", "pending")].append(sample)

    for key, samples in sorted(groups.items()):
        counts = Counter(status for status, _ in samples)
        times = sorted(ms for status, ms in samples if status == "started")
        known = len(times) + counts["failed"]
        rate = f"{100 * len(times) / known:.1f}%" if known else "—"
        p50 = median(times) if times else "—"
        p95 = times[ceil(0.95 * len(times)) - 1] if times else "—"
        print(*key, f"started={len(times)} failed={counts['failed']}",
              f"cancelled={counts['cancelled']} unconfirmed={counts['unconfirmed']}",
              f"success={rate} median_ms={p50} p95_ms={p95}")
    if not groups:
        print("Нет данных о запуске в новом формате.")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=argparse.FileType("r", encoding="utf-8"))
    summarize(parser.parse_args().log)
