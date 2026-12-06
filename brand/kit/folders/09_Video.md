# 09_Video

Videos, animated logo, screen recordings.

## What is here (2026-12-06)

Motion graphics built from the brand templates, not recordings of the program. English captions are burned in; the sound track is silent (add music on the platform if you like).

| File | Format | Length | Shows |
|---|---|---|---|
| `typoglot-reel-fix-1080x1920.mp4` | vertical, Reels / Shorts / TikTok | 14.4 s | Fix as you type: `ghbdtn → привет`, `руддщ → hello`, `lzre. → дякую` |
| `typoglot-reel-fix-cover-1080x1920.png` | cover for the clip above | | |
| `typoglot-short-match-1080x1920.mp4` | vertical | 16 s | Match the chat: Ukrainian chat, English chat, the badge changes before the first letter |
| `typoglot-short-match-cover-1080x1920.png` | cover for the clip above | | |
| `typoglot-x-fix-1600x900.mp4` | landscape, X / LinkedIn | 9.6 s | Fix as you type, short loop |
| `typoglot-x-fix-poster-1600x900.png` | poster frame for the clip above | | |

Built by `brand/tools/video/render_video.js` in the repository; scenes are the `.html` files next to it. Real screen recordings are still to come before release.

## Ideas, in priority order

1. 15-second demo: type `ghbdtn`, press space, it becomes `привет`, badge switches to RU. Loop for social and the site.
2. Match the chat: switch between a Ukrainian and an English chat; the badge changes before the first letter.
3. Animated logo (intro and outro, 1–2 s).
4. Product Hunt / YouTube walkthrough, 60–90 s.

## Signature motion

The two halves of the split "o" align for 240 ms, pause 400 ms, return in 240 ms, curve `cubic-bezier(0.2, 0, 0, 1)`. Use in intros, site loading, animated social logo, installer finish. Never animate the layout badge or the tray icon.

## Formats

Vertical 1080×1920 (Reels, Shorts, TikTok; keep 250 px at the top and 340 px at the bottom clear), square 1080×1080, landscape 1920×1080. Burn in English captions: many people watch muted.
