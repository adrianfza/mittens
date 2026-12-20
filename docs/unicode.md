# Accents, flags and emoji

mittens draws one character per cell. That is simple and fast, and it is right
for nearly all text, but it means some things that need a *shaped* line of text
do not look like they do in a browser. This page says which, so you know what to
expect. `tests/unicode_marks.rs` and `tests/fixtures/unicode_marks.ans` keep it true.

## What works

- **Accented letters**, written as one character (`ă`, `ș`, `ț`, `é`) or as a
  letter plus a combining mark (`s` and U+0326 for `ș`). Both take one cell. Marks
  are drawn on top of their letter, and several marks on one letter stack in
  the order they arrive.
- **Chinese, Japanese and Korean** and other wide characters take two cells.
- **Emoji** such as 😀 take two cells and are drawn in one color (color emoji
  come with DirectWrite, see the [roadmap](roadmap.md)).

## What does not look joined

| You type | What mittens shows |
|---|---|
| A flag, 🇷🇴 | Two regional-indicator letters in two cells, not one flag |
| A skin tone, 👍🏽 | The hand and a separate colored square, four cells |
| A joined sequence, 👨‍👩‍👧 | The three people side by side, six cells |
| A heart with the emoji selector, ❤️ | The text-style heart in one cell |
| A keycap, 1️⃣ | The digit with the keycap mark drawn over it |
| Thai vowels, Devanagari conjuncts | Each part in its own cell; they are not reshaped |

These are the same limits as Alacritty and as a terminal that keeps one cell per
character. The programs in the terminal count cells the same way (a shell's
idea of how wide a line is has to agree with the screen, or the cursor lands in
the wrong place), which is why mittens does not merge them on its own. Joining
them would need shaping, which is the DirectWrite step in the roadmap.

## If an accent is cut off

Accents above capital letters and the comma below `ș` and `ț` have to fit in the
line the font asks for. If one is clipped at the top or the bottom, raise
`line_height` a little:

```toml
line_height = 1.15
```

In the test pictures made under Wine, which uses a stand-in for Cascadia Mono,
the default line height cut them and `1.15` fixed it. Cascadia Mono and Consolas
have not been looked at on a real PC yet; if they clip, tell me.
