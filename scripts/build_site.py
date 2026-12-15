#!/usr/bin/env python3
"""Builds the website into a folder for GitHub Pages.

Copies site/, fills in the address and the version, adds the README
screenshots, turns docs/GUIDE.md (the guide the app shows) into guide.html,
and writes the sitemap. Standard library only, so CI needs nothing extra.

Usage: build_site.py [OUT]   (default: _site)
Env:   SITE_BASE — the site's address, ending in a slash.
"""
import datetime
import html
import re
import shutil
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
BASE = __import__("os").environ.get("SITE_BASE", "https://doanthaibao.github.io/universal-git-desktop/")


def version() -> str:
    match = re.search(r'^version = "([^"]+)"', (ROOT / "Cargo.toml").read_text(), re.M)
    return match.group(1) if match else ""


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def inline(text: str) -> str:
    text = html.escape(text, quote=False)
    return re.sub(r"`([^`]+)`", r"<code>\1</code>", text)


def guide() -> tuple[str, str]:
    """The guide's chapters as navigation links and as HTML."""
    nav, out, para, items, kind = [], [], [], [], None

    def flush():
        nonlocal para, items, kind
        if para:
            out.append(f"<p>{inline(' '.join(para))}</p>")
            para = []
        if items:
            out.append(f"<{kind}>" + "".join(f"<li>{inline(i)}</li>" for i in items) + f"</{kind}>")
            items, kind = [], None

    for line in (ROOT / "docs" / "GUIDE.md").read_text().splitlines():
        if line.startswith("# "):
            flush()
            out.append(f"<h1>{inline(line[2:])}</h1>")
        elif line.startswith("## "):
            flush()
            title = line[3:]
            nav.append(f'        <a href="#{slug(title)}">{html.escape(title)}</a>')
            out.append(f'<h2 id="{slug(title)}">{inline(title)}</h2>')
        elif line.startswith("- "):
            if para or kind == "ol":
                flush()
            kind = "ul"
            items.append(line[2:])
        elif re.match(r"\d+\. ", line):
            if para or kind == "ul":
                flush()
            kind = "ol"
            items.append(re.sub(r"^\d+\. ", "", line))
        elif not line.strip():
            flush()
        else:
            if items:
                flush()
            para.append(line.strip())
    flush()
    return "\n".join(nav), "\n".join("        " + block for block in out)


def fill(text: str, today: str) -> str:
    return text.replace("{{BASE}}", BASE).replace("{{VERSION}}", version()).replace("{{DATE}}", today)


def main() -> None:
    out = Path(sys.argv[1] if len(sys.argv) > 1 else "_site").resolve()
    today = datetime.datetime.now(datetime.timezone.utc).date().isoformat()
    if out.exists():
        shutil.rmtree(out)
    out.mkdir(parents=True)
    for path in (ROOT / "site").iterdir():
        if path.name.endswith(".template.html"):
            continue
        if path.suffix in {".html", ".txt", ".xml", ".css", ".js"}:
            (out / path.name).write_text(fill(path.read_text(), today))
        else:
            shutil.copy2(path, out / path.name)
    shutil.copytree(ROOT / "docs" / "screenshots", out / "screenshots")
    nav, content = guide()
    template = (ROOT / "site" / "guide.template.html").read_text()
    (out / "guide.html").write_text(fill(template, today).replace("{{NAV}}", nav).replace("{{CONTENT}}", content))
    pages = [("", "1.0", "weekly"), ("guide.html", "0.8", "monthly")]
    urls = "".join(
        f"  <url><loc>{BASE}{page}</loc><lastmod>{today}</lastmod>"
        f"<changefreq>{freq}</changefreq><priority>{priority}</priority></url>\n"
        for page, priority, freq in pages
    )
    (out / "sitemap.xml").write_text(
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n' + urls + "</urlset>\n"
    )
    (out / ".nojekyll").write_text("")
    print(f"site built in {out}")


if __name__ == "__main__":
    main()
