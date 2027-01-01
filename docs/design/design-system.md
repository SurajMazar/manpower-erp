# Design system

**Ink and paper.** The office this is for works with passports, stamps, receipts and ledgers, so the interface borrows their order: ink blue for
action, stamp red for what is late, marigold for what waits, paper tones behind white sheets. It is made for people who look at it eight hours a day.

Everything visible is built on [Ant Design](https://ant.design) 6. There is no second component library.

## Where things are

| Folder in `apps/web/src` | Holds |
| --- | --- |
| `design-system/tokens` | Every fixed value: colours, the five legs, sizes, density, motion, layers |
| `design-system/theme` | Brand colours to tokens, tokens to Ant Design, and the only `ConfigProvider` |
| `design-system/components` | Our components, composed from Ant Design. Screens use Ant Design directly only where it fits as it is |
| `design-system/patterns` | Things of this trade: journey line, board, passport booklet, boarding pass, meter |
| `features/<area>` | The screens. Files under `app/` only name them |

## Colour

A theme is a small, checked set of values (`theme/theme.ts`), never free CSS. The API refuses colour pairs under 4.5:1. Order of precedence: what a
person chose, then what the office published, then the defaults. The choice sits in a cookie so that the first picture is already right.

- **Meaning:** green is settled, amber waits, red is late or refused, blue is running, grey is over. Always with a word.
- **The five legs** (register, select, medical, visa, travel) keep their colour on every screen: board, journey line, lists, portal.
- **Charts** use two series at most, chosen to stay apart for colour-blind readers, and have a table beside them.

## Type and measure

IBM Plex Sans with its Devanagari, and Plex Mono for numbers, references and money. Sizes 12, 13, 14, 16, 20, 26 (34 on the website). Spacing 4, 8, 12,
16, 20, 24, 32, 40, 48. Corners 4 px. Shadows only on what floats. Table rows 32, 40 or 46 px, by personal choice.

## Finding one's way

A narrow rail holds the kinds of work (Today, People, Employers, Papers, Money, Office, Admin), the panel beside it the pages of one kind. Both show only
what the person may open. ⌘K searches records, pages and actions. On a phone the four most used places and the menu sit at the bottom.

| Width | What changes |
| --- | --- |
| from 1536 | Side columns beside registers |
| from 1280 | Panel open unless folded by hand |
| from 768 | Panel folds away; long tables scroll inside themselves, the page never does |
| below 768 | Tables become lists, sheets fill the screen, controls are 44 px high |

## Which component for what

| Task | Use |
| --- | --- |
| Records | `Table` with `useLayout` (columns, order, width and density are kept per person) |
| Reading one record | `KeyValue`; history as a timeline |
| Create or edit without losing the list | `Sheet`. Long entries get a page of their own |
| A decision | `confirm({ title, action, danger, reason })`. It names the effect. Never `window.confirm` |
| A date | `DateInput` and `DateRange`, in AD or BS. Stored as AD. Nothing else converts dates |
| Money | `money()`, from the strings of the API. The interface adds up with whole paisa only to show a difference; the API decides |
| A short message | `toast()`. There is no second way |

Write in the words of the office. A button says what happens, and the message afterwards uses the same verb.

## Nothing typed is lost

`useForm` marks a page as unsaved. `LeaveGuard` asks before a link leaves it, sheets ask before they close, the browser asks before the tab closes.
New candidates and vouchers are kept as drafts on the server, also when the person leaves at once.

Text typed before the scripts have arrived, or filled in by a password manager, is taken over by `Input` and `Textarea`. Nothing may rebuild the
page after loading, which is why reduced motion is not switched through Ant Design's `motion` token.

## Checks

| File | Checks |
| --- | --- |
| `e2e/layout.spec.ts` | 23 screens at 1440, 1024, 768, 390 and 360: no sideways scrolling, one title, no errors, axe (WCAG 2.2 AA) |
| `e2e/visual.spec.ts` | Ten screens against pictures. Text is drawn differently on each system, so it runs on macOS only, not in CI |
| `e2e/small.spec.ts` | The journey line and the website's header on phones |
| `e2e/leave.spec.ts` | Unsaved entries and drafts |
| `e2e/early.spec.ts` | Typing before the scripts have arrived, with and without reduced motion |

After an intended change: `pnpm --filter @erp/web exec playwright test visual --update-snapshots`, then look at the new pictures before committing.

## Known limits

- Ant Design's "more" button for tabs that do not fit lacks a role that axe expects. The tabs themselves work with the keyboard.
- The menus of the staff app and the steps of the second factor are in English.
- The page editor works with sections in a list, not with free placement.
