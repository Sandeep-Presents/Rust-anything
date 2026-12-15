"""Refresh a dated README snapshot with gh and the public npm API. No user records stored."""
import csv
import datetime as dt
import json
from pathlib import Path
import subprocess
import sys
import urllib.request

ROOT = Path(__file__).resolve().parents[1] / "docs/assets"
REPO = "erkamyaman/rust-anything"
DATA = ROOT / "activity.csv"


def github(path):
    return json.loads(subprocess.check_output([
        "gh", "api", "-H", "Accept: application/vnd.github.star+json", f"repos/{REPO}{path}"
    ]))


def refresh():
    repo = github("")
    start = dt.date.fromisoformat(repo["created_at"][:10])
    end = dt.datetime.now(dt.timezone.utc).date() - dt.timedelta(days=1)
    # npm can lag UTC. Use only days returned by the API.
    url = f"https://api.npmjs.org/downloads/range/{max(start, end-dt.timedelta(days=29))}:{end}/rust-anything"
    with urllib.request.urlopen(url, timeout=30) as response:
        days = json.load(response)["downloads"]
    rows = [["npm", d["day"], d["downloads"]] for d in days]
    # Sample every thousandth currently visible star. Removed stars are absent.
    for rank in range(1000, repo["stargazers_count"] + 1, 1000):
        page = github(f"/stargazers?per_page=100&page={rank//100}")
        stamp = page[99]["starred_at"][:10]
        if stamp <= days[-1]["day"]:
            rows.append(["stars", stamp, rank])
    render(rows)
    with DATA.open("w", newline="") as f:
        writer = csv.writer(f, lineterminator="\n")
        writer.writerow(["series", "utc_date", "value"])
        writer.writerows(rows)


def render(rows):
    svg = ['<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 840 210" font-family="sans-serif" fill="#f6ede4">',
           '<title>GitHub stargazer milestones and daily npm downloads</title>',
           '<rect width="840" height="210" rx="12" fill="#19191d"/>']
    for left, series, label in [(32, "stars", "GitHub stars · sampled"), (454, "npm", "npm downloads · daily")]:
        values = [(dt.date.fromisoformat(d), int(v)) for s,d,v in rows if s == series]
        dates = [d for d,_ in values]
        if len(values)<2 or dates != sorted(dates) or dates[0]==dates[-1]:
            raise ValueError(series)
        peak = max(v for _,v in values)
        span = (dates[-1]-dates[0]).days
        svg.append(f'<text x="{left}" y="34" font-size="19" font-weight="600">{label}</text>')
        svg.append(f'<text x="{left+354}" y="34" font-size="16" text-anchor="end">{peak:,}</text>')
        svg.append(f'<path d="M{left} 160h354" stroke="#aaa"/>')
        for day,value in values:
            x = left+6+342*(day-dates[0]).days/span
            h = 102*value/peak
            if series == "stars":
                svg.append(f'<circle cx="{x:.1f}" cy="{160-h:.1f}" r="4" fill="#ff965c"/>')
            else:
                svg.append(f'<rect x="{x-4:.1f}" y="{160-h:.1f}" width="8" height="{h:.1f}" fill="#7bd7cb"/>')
        for x,day,anchor in [(left,dates[0],"start"),(left+354,dates[-1],"end")]:
            svg.append(f'<text x="{x}" y="188" font-size="14" text-anchor="{anchor}">{day}</text>')
    (ROOT / "activity.svg").write_text("\n".join(svg+["</svg>",""]))


if __name__ == "__main__":
    if sys.argv[1:] == ["--refresh"]:
        refresh()
    else:
        with DATA.open() as f:
            render(list(csv.reader(f))[1:])
