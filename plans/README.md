# Animation Improvement Plans (`vasyan-gpui`)

Base commit: `40024b7`

| # | Title | Severity | Status | Dependencies |
| --- | --- | --- | --- | --- |
| [001](001-motion-tokens-and-reduced-motion.md) | Centralize motion tokens, Spring1D, reduced-motion, and event-driven ticker | MEDIUM / LOW | DONE | — |
| [002](002-overlay-queue-and-symmetric-now-playing.md) | Floating overlay Queue Drawer and symmetric spring Now Playing | HIGH | DONE | 001 |
| [003](003-direct-manipulation-sliders-and-scroll.md) | 1:1 drag Seek/Volume sliders and touchpad-aware SmoothScroll with lyrics cooldown | HIGH | DONE | 001 |
| [004](004-lyrics-tabs-press-feedback-and-polish.md) | Symmetric lyrics fade, fast tab switch, tactile press feedback, and polish | MEDIUM / LOW | DONE | 001, 002 |

## Recommended Execution Order

1. `001-motion-tokens-and-reduced-motion.md`
2. `002-overlay-queue-and-symmetric-now-playing.md`
3. `003-direct-manipulation-sliders-and-scroll.md`
4. `004-lyrics-tabs-press-feedback-and-polish.md`
