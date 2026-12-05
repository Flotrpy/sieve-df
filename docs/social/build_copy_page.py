#!/usr/bin/env python3
"""Build docs/social/copy-paste.html: one page with a Copy button for every post.

    python3 docs/social/build_copy_page.py

Reads docs/social/posts/*.md and docs/images/ALT.md. {{IMG}} in a post is replaced in the
browser by the image base URL typed at the top of the page.
"""
import json
import re
from pathlib import Path

root = Path(__file__).parent
posts = {p.stem: p.read_text() for p in (root / "posts").glob("*.md")}
alt = {}
for line in (root.parent / "images" / "ALT.md").read_text().splitlines():
    m = re.match(r"- `([^`]+)`: (.*)", line)
    if m:
        alt[m.group(1)] = m.group(2)

devto = posts["devto"]
fm, body = re.match(r"---\n(.*?)\n---\n(.*)", devto, re.S).groups()
meta = dict(l.split(": ", 1) for l in fm.splitlines())
x_tweets = []
for blk in re.split(r"\n\n", posts["x-thread"].strip()):
    head, *rest = blk.split("\n")
    img = re.search(r"image: ([\w.\-]+)", head)
    x_tweets.append({"label": head.split(" ")[0], "image": img.group(1) if img else None, "text": " ".join(rest)})
hn = posts["hn"]
hn_title = re.search(r"Title:\n(.*?)\n\nURL:", hn, re.S).group(1).strip()
hn_url = re.search(r"URL:\n(.*?)\n\nFirst comment", hn, re.S).group(1).strip()
hn_comment = hn.split("First comment (post it right after submitting):\n", 1)[1].strip()
rd = posts["reddit"]
rd_sub = re.search(r"Subreddit: (.*)", rd).group(1)
rd_title = re.search(r"Title:\n(.*?)\n\nBody:", rd, re.S).group(1).strip()
rd_body = rd.split("Body:\n", 1)[1].strip()

data = {
    "devto": {"title": meta["title"], "tags": meta["tags"], "front": fm, "body": body.strip()},
    "x": x_tweets,
    "bluesky": posts["bluesky"].strip(),
    "linkedin": posts["linkedin"].strip(),
    "hn": {"title": hn_title, "url": hn_url, "comment": hn_comment},
    "reddit": {"sub": rd_sub, "title": rd_title, "body": rd_body},
    "images": [{"file": f, "alt": a} for f, a in alt.items()],
}
payload = json.dumps(data).replace("</", "<\\/")

html = (root / "copy_page_template.html").read_text().replace("/*DATA*/", "const DATA = " + payload + ";")
(root / "copy-paste.html").write_text(html)
print("wrote", root / "copy-paste.html", len(html) // 1024, "KB")
