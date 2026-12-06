#!/usr/bin/env python3
"""Make the data files for the Qassa roadmap dashboard.

Reads docs/roadmap-status.json (milestones) and asks GitHub, through the
`gh` CLI, for recent commits and the latest run of each workflow.
Writes milestones.json, activity.json and builds.json into OUT_DIR,
each as {"rows": [...], "meta": [...]}.

Usage: python3 scripts/roadmap-dashboard-data.py OUT_DIR [STATUS_FILE]
"""
import json
import subprocess
import sys
from datetime import datetime, timedelta, timezone
from pathlib import Path

REPO = "yasserlhmd/qassa"


def gh(path):
    out = subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True).stdout
    return json.loads(out)


def main():
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    status_file = Path(sys.argv[2]) if len(sys.argv) > 2 else Path(__file__).resolve().parent.parent / "docs/roadmap-status.json"
    status = json.loads(status_file.read_text(encoding="utf-8"))
    now = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")

    rows = sorted(status["milestones"], key=lambda m: m["order"])
    (out / "milestones.json").write_text(json.dumps({
        "rows": rows,
        "meta": [{"label": "From", "value": f"{REPO} docs/roadmap-status.json"},
                 {"label": "Status file updated", "value": status.get("updated", "")},
                 {"label": "Read at", "value": now}],
    }, ensure_ascii=False, indent=1), encoding="utf-8")

    since = (datetime.now(timezone.utc) - timedelta(days=30)).strftime("%Y-%m-%dT%H:%M:%SZ")
    commits = []
    for page in (1, 2, 3):
        batch = gh(f"repos/{REPO}/commits?sha=main&since={since}&per_page=100&page={page}")
        commits += batch
        if len(batch) < 100:
            break
    act = [{
        "sha": c["sha"][:7],
        "date": c["commit"]["committer"]["date"],
        "day": c["commit"]["committer"]["date"][:10],
        "title": c["commit"]["message"].splitlines()[0][:140],
        "url": c["html_url"],
    } for c in commits]
    (out / "activity.json").write_text(json.dumps({
        "rows": act,
        "meta": [{"label": "From", "value": f"GitHub API, commits on main of {REPO}, last 30 days"},
                 {"label": "Read at", "value": now}],
    }, ensure_ascii=False, indent=1), encoding="utf-8")

    runs = gh(f"repos/{REPO}/actions/runs?branch=main&per_page=60").get("workflow_runs", [])
    latest = {}
    for r in runs:
        latest.setdefault(r["name"], r)
    builds = [{
        "workflow": name,
        "status": r["status"],
        "conclusion": r["conclusion"] or "",
        "date": r["updated_at"],
        "url": r["html_url"],
    } for name, r in sorted(latest.items())]
    (out / "builds.json").write_text(json.dumps({
        "rows": builds,
        "meta": [{"label": "From", "value": f"GitHub API, latest run of each workflow on main of {REPO}"},
                 {"label": "Read at", "value": now}],
    }, ensure_ascii=False, indent=1), encoding="utf-8")
    print(f"{len(rows)} milestones, {len(act)} commits, {len(builds)} workflows -> {out}")


if __name__ == "__main__":
    main()
