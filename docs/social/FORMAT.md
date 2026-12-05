# Post format (the one the owner approved)

When asked to prepare posts for a release or write-up, deliver them as **one copy-and-paste
artifact page** built the same way as `docs/social/copy-paste.html`, with the post sources in
`docs/social/posts/`. The owner liked this format and wants it reused.

## The page

- Plain white, neutral Inter type, thin borders; light and dark via `prefers-color-scheme`.
- Header, then an **image base URL** field (the images' hosting URL; `{{IMG}}` in the posts is
  replaced by it when copying), then tabs: **DEV Community, X thread, Bluesky, LinkedIn, Hacker
  News, Reddit, Images and alt text**.
- Every piece of text sits in a grey block with its own **Copy** button and a character count
  (red over the platform limit: X 280, Bluesky 300, LinkedIn 3000, HN title 80).
- DEV tab: separate Copy buttons for **Title**, **Tags (four)**, **Body (Markdown)** and
  **Everything with front matter**, plus a short numbered "how to paste" list.
- X tab: one card per post with `n/N`, the image to attach, the count, and Copy.
- HN tab: title, URL, first comment. Reddit tab: subreddit note, title, body.
- Images tab: file, alt text, **Copy alt** and **Copy URL** buttons.
- Build it with a small script from the post files (`build_copy_page.py` plus
  `copy_page_template.html`), publish it as an artifact, and give the link.

## The DEV post (modelled on the owner's CFD post)

Narrative first-person title that states the surprise. Four tags. Sections in this order:
**The idea**, **How it works / scoping**, **First results** (a table), **What it found**,
**Where it went wrong / what lied to me** (numbered), **What I'd tell myself at the start**
(bullets), **Honest limits**, **Try it** (shell block with the exact commands). A line near the
top links the repo ("Code, data and every result: ..."). Add an "Update" note at the top if
results were rechecked later.

## Rules for the content

- Every number comes from a real run in the repo; say raw findings versus distinct bugs.
- State the limits plainly (vocabulary size, single run, no error bars, what was not tested).
- Do not claim upstream maintainers confirmed anything unless they did.
- Figures follow `docs/social/DESIGN.md` (headline states the finding, direct labels,
  colour-blind-safe palette, alt text for every image).
