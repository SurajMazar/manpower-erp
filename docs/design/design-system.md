# Design system

Direction: a calm working tool. Dense tables, quiet surfaces, one brand colour, no decorative gradients.

## Colour tokens

Defined once in `apps/web/src/app/globals.css` as CSS variables, overridden by the published theme.

| Token | Use |
| --- | --- |
| `--bg`, `--surface`, `--surface-2` | Page, panel, inset or hovered row |
| `--border`, `--border-strong` | Dividers, control outlines (3:1 against surface) |
| `--text`, `--text-muted` | Body, secondary (both at least 4.5:1) |
| `--primary`, `--on-primary`, `--primary-soft` | Main action, selection |
| `--accent` | Highlights on the public website |
| `--ok`, `--warn`, `--danger`, `--info` and `-soft` forms | Status, always with a word, never colour alone |

Modes: light, dark, high contrast. The theme editor refuses colours that fail 4.5:1 against their text.

## Type, space, shape

- Inter for Latin, Noto Sans Devanagari for Nepali. Sizes 12, 13, 14 (base), 16, 20, 26. Figures in tables use tabular numerals.
- Spacing scale: 4, 8, 12, 16, 24, 32, 48 px. Row height 36 px compact, 44 px comfortable.
- Radius token `--radius` (default 6 px). Shadows only on floating layers.

## Breakpoints

| Width | Behaviour |
| --- | --- |
| ≥ 1280 | Sidebar expanded, filters inline, detail in two columns |
| 1024–1279 | Sidebar collapses to icons |
| 768–1023 | Sidebar becomes a sheet, single-column detail |
| < 768 | Tables become stacked records, primary action stays reachable, forms full width |

## Component inventory

Button, IconButton, Field, Input, Textarea, Select, Combobox (record picker), Checkbox, Switch, DateField
(AD with BS shown), MoneyField, FileDrop, Badge, StatusBadge, Table (stacks on mobile), Pagination, FilterBar,
Dialog, Sheet, ConfirmDialog, Menu, Tabs, Tooltip, Toast, Skeleton, EmptyState, ErrorState, DeniedState,
PageHeader, Breadcrumbs, Timeline, KeyValue, StatTile, CommandPalette.

## Interaction conventions

- Create and edit open in a sheet; destructive or irreversible actions use a confirm dialog that names the effect.
- An action's label stays the same from button to toast: “Dispatch passport” → “Passport dispatched”.
- Motion is 120–200 ms on opacity and transform only, and is removed under reduced-motion.
- Buttons the user may not use are not shown; a page they may not open says which permission is missing.

## Accessibility

Target WCAG 2.2 AA: visible focus ring, labelled controls, errors linked with `aria-describedby` and
announced, 24 px minimum targets, skip link, landmarks, text resizable to 200 %.
