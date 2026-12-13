# Typoglot: brief for AI agents

Read this file first, then `brand-facts.json`. Together they are everything you may say about Typoglot. If a fact is not in them, ask the owner instead of guessing.

Owner: Andrii Borysov (Andrew). He writes in Russian; reply to him in Russian. Everything public-facing is in English unless a task says otherwise.

## 1. What Typoglot is

A Windows app that fixes words typed in the wrong keyboard layout and switches to the right language before you start, by reading the chat you're in. No AI models, no cloud: words are checked on your computer, and nothing you type is stored or sent.

- Slogan: **Type in any language. Never the wrong one.**
- Promise: **The right language, before the first letter.**
- Positioning line (owner's decision, 2026-12-06): **No AI models. No cloud.** Say it in every post, bio and page. Rules in section 3a.
- Website: https://typoglot.com · Contact: hello@typoglot.com · Publisher: Andrii Borysov

## 2. Current status — check before every post

| Fact | Now (2026-12-06) |
|---|---|
| Released? | **No.** Say "Coming soon for Windows". Never "download now", "available", "try it". |
| Price | 19.99 once or 4.99 a month, USD or EUR by country. Announced, **not on sale yet**. Never "free", "trial", "discount", except the waitlist offer below. |
| Waitlist | typoglot.com collects emails: "Leave your email and get a month of Typoglot free at launch." One email on launch day, with a code. Use this exact offer; promise nothing more. |
| Languages | English, Russian, Ukrainian only. Others are "on the way"; never list Greek, German etc. as supported. |
| Account and activation | **Online activation with a licence key** (owner's decision, 2026-12-06). The program goes online only to activate a copy and confirm the licence; what you type is never sent. The details are not designed yet, so don't describe how activation works. Never say "works offline", "no network code", "no internet needed", "no account", "no sign-up", "no login". |
| Undo | One key right after a fix brings the word back: the Pause key by default, and the user can choose another in settings. **Never say Backspace undoes a fix** (owner's decision, 2026-12-10): Backspace is an ordinary key. Pictures `post-undo` and `ph-gallery-5-undo` were redrawn on 2026-12-10; copies made earlier show the Backspace line and must not be posted. |
| macOS | "Next", no date. |
| Social accounts | Live: X `x.com/typoglot`, YouTube `youtube.com/@typoglot`, Instagram `instagram.com/typoglot`, Threads `threads.com/@typoglot`. Founder profiles: Indie Hackers and Product Hunt `andrewborysov`, AlternativeTo `typoglot`. Not created: TikTok, Telegram, Bluesky, LinkedIn. Full list: `11_Accounts`. |
| Who approves | **The owner approves every post before it goes out.** A draft in `12_Campaigns` is not an approval. Never ask for upvotes, likes or reviews. |
| Numbers | No speed, accuracy, download or user numbers may be published. |

When `brand-facts.json` → `product.release.date` is filled, the product is out: switch CTAs to "Download for Windows" and use the release-day texts.

## 3. Voice in 8 rules

1. Show, don't claim. `ghbdtn → привет` beats any adjective.
2. Short and plain. One thought per sentence.
3. Never blame the user for a wrong layout.
4. A wink, not a joke. Light self-irony about typos is fine on social, never in product UI.
5. Precise about privacy: say what exactly does not leave the computer. Copy privacy answers from `06_Copy/faq.md` word for word.
6. Sentence case. US spelling. No exclamation marks (at most one per page).
7. Never use: AI-powered, magic, seamless, revolutionary, intelligent, smart, effortless, game-changer, spy, keylogger (not even "we're not a keylogger"), military-grade. The word "AI" appears only in the positioning line and its approved sentences (section 3a).
8. Never name or criticise competitors. Never use country flags for languages; Ukrainian is **UA**, not UK. No language is "the main one".

Product words: Fix as you type · Match the chat · Layout badge · Undo fix · Pause / Pause for this app · Why panel · layout (not "keyboard language").

## 3a. "No AI models. No cloud." — how to say it

This is the main difference from everything else on the market. Lead with it or end with it, in the owner's exact words.

Say:

- **No AI models. No cloud.** (the line itself; in a row of facts: "No AI models · No cloud · Nothing stored")
- "There are no AI models in Typoglot and nothing runs in a cloud."
- "It checks each word against dictionaries and letter statistics, right on your computer."
- "What you type never leaves your computer."
- "Words are checked on your computer, not on a server."

Never say:

- "We don't use AI", "made without AI", "AI-free company": the claim is about what is inside the program, not about how it is made or promoted.
- "No machine learning anywhere", "no algorithms", "100% human": not what the owner claims.
- "Works offline", "no network code", "no internet needed", "it can't send anything": the program goes online to activate a copy, confirm the licence and check for a new version (ADR-045). "No cloud" means your typing is never sent to or processed on a server. If someone asks whether it needs the internet, answer: "Only to activate your copy, confirm your licence and check for a new version. What you type is never sent anywhere."
- Anything against AI or other products. No mockery, no fear. State the fact and move on.
- `#AI`, `#NoAI` and other AI hashtags.

If asked how a chat's language is found in an app that doesn't show its text to other programs, answer from `06_Copy/faq.md` ("Does Typoglot read my screen?"): it uses the text recognition built into Windows, on the computer; Typoglot ships no model of its own.

## 4. Which file to use

| Task | Use |
|---|---|
| Write a post, ad or reply | `06_Copy/launch-posts.md`, `taglines.md`, `faq.md` |
| Fill a profile (bio, about) | `06_Copy/social-bios.md` (lengths already checked) |
| Avatar / cover for a platform | `04_Social/avatars`, `04_Social/covers` — table in `06_Copy/social-bios.md` |
| Picture for a post | `04_Social/posts` (square, portrait, landscape, story) |
| Reels, Shorts, short clips | `09_Video` (vertical 1080×1920 with covers, landscape 1600×900) |
| Ready campaign posts | `12_Campaigns/YYYY-MM-name/posts.md` and `posts.json` |
| Link preview, repo preview | `04_Social/link-previews` |
| Product Hunt | `04_Social/product-hunt`, tagline in `social-bios.md` |
| Logo on someone else's page | `02_Logo` — colour version on light, inverse on dark; PNG for docs, SVG for web |
| App icon, store tiles | `03_App-icon`, `03_App-icon/store` |
| Journalist or partner asks for info | `07_Press-kit` (PDF + fact sheet) |
| Store listing | `06_Copy/descriptions.md` |
| Colours, fonts in code | `01_Brand-book/tokens.json` |
| Any doubt about brand rules | `01_Brand-book/Typoglot-brand-book.pdf` |

Never redraw or retype the logo; use the files. Never edit images in this folder in place: put new versions in `_Inbox` and tell the owner.

## 5. Making new pictures

Prefer the ready images. For new ones:

- Colours: ink `#1C2360` background or paper `#F6F4EF`; signal `#FF5B2E` only for the arrow, strike-through and small accents (≤ 10% of the area).
- Fonts: Manrope ExtraBold for headlines, Inter for text, JetBrains Mono for typing demos and language codes.
- Signature visual: wrong word muted and struck through in signal → signal arrow → right word. Show at least two different languages across a series.
- Bottom line: "Coming soon for Windows · typoglot.com".
- The templates live in the repository: `brand/tools/render_kit.py` (`--released` switches the bottom line).

## 6. Before you publish anything

- [ ] Status rules in section 2 respected (not released, no prices "on sale", only EN/RU/UA).
- [ ] No banned words, no competitor names, no flags.
- [ ] "No AI models. No cloud." is there, worded as in section 3a.
- [ ] Every number is in `brand-facts.json`.
- [ ] Privacy statements copied, not paraphrased.
- [ ] Right image size for the platform.
- [ ] Logged in `12_Campaigns/Typoglot-content-log` (date, platform, text, image, link).
- [ ] The owner approved this exact post (text and media) before publishing.
- [ ] Before release, the post points to the waitlist form on typoglot.com.
- [ ] Anything paid, anything that speaks for Andrew personally, and every account sign-up: ask Andrew first.

## 7. Where to put things

New files go to `_Inbox` unless the task says otherwise. Names: Latin letters, lowercase, hyphens, size in the name for images (`typoglot-post-launch-1080x1350.png`). Campaign material: `12_Campaigns/YYYY-MM-name/`. Real product screenshots: `08_Product-screenshots`. Never store passwords or 2FA codes anywhere in this folder.
