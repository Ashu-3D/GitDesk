# GitDesk — Design

## World: Quarry

GitDesk as a quiet professional tool on warm paper. A dark icon rail carries the pages; the
work area is a warm light canvas; one green-teal marks every action that matters. Chosen from
the live mockups `.impeccable/mocks/v3/world-c-quarry.html` over the Ledger and Tide worlds.

## Product truth

Native Git client for Windows, macOS, Linux, built on GPUI (Zed). Operate mode: the visitor
reviews changes, stages them, commits, and follows commits to the remote. GitHub Desktop
habits stay: checkboxes to include files, commit composer under the changed-files list, diff
on the right.

## Palette

Both appearances come from this world; dark is the inversion of the same inks.

| Token | Light | Dark |
|---|---|---|
| background | `#f4f3ee` warm paper | `#121814` |
| foreground (ink) | `#191f1c` | `#e8efea` |
| muted (cards, wells) | `#e9e7de` | `#1a231e` |
| muted_foreground | `#66716a` | `#9aa69e` |
| border | `#e0ded5` | `#2e3a32` |
| accent (hover wash) | `#e0f0e8` | `#1d2b23` |
| primary (teal) | `#0e8a60` | `#2fbf8f` |
| primary_foreground | `#fffefb` | `#06231a` |
| ring / selection | teal | teal |
| added / removed | `#1a7a3d` / `#c04a3a` | `#63c48f` / `#e88a78` |
| code: keyword / string / number | `#7a3e9d` / `#7a5200` / `#1b5aa6` | `#c49bea` / `#e0b060` / `#7fb2ff` |

The rail is `--ink` in both themes. Green and red mean added and removed, nothing else, so code in a diff is colored in violet, amber and blue, and comments in muted_foreground.

## Type

Archivo for everything (400 body, 500 medium, 600 semibold, 700 bold); Spline Sans Mono for
hashes, counts, paths and code. No condensed face. Heading weight is bold with tight
tracking; nothing else is tracked.

## Shape and depth

Radii: 8px on controls, 12px on cards and dialogs, full rounds on pills and count chips.
Shadows: one soft offset shadow under floating layers (dialogs, popovers); the flat layout
carries no shadow. Structural rules are 1.5px ink; hairlines between rows are 1px border.

## Components

- Icon rail: 56px, ink background, 38px icon buttons, active = teal square, drawn 1.6px icons.
- Top bar: 52px paper, repo and branch as pill controls, right-aligned sync controls with the
  "2 ahead" mono chip, overflow actions in a chevron pill.
- Composer: card on the muted well with a 1.5px ink border, summary + description, primary
  teal commit button.
- Diff rows: added and removed tint their whole row; the rest stays paper.
