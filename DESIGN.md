# Design System: veedi

## Aesthetic Direction
- **Identity**: Crisp, utilitarian Windows-native file explorer with zero decorative clutter.
- **Surfaces**: Solid neutral surfaces (no glassmorphism, no generic blue-purple gradients, no pervasive drop shadows). Elevation is reserved exclusively for modal dialogs and context menus.
- **Typography**: System UI sans-serif for labels/metadata, monospace for full paths and byte/hex alignment.
- **Spacing & Radii**: 4px base grid; `4px` radius for controls/rows, `6px` for panels/cards, `8px` for modals.

## Color Tokens (WCAG 2.2 AA Verified)

### Light Theme
| Token | Hex | Usage | Contrast Verified |
| :--- | :--- | :--- | :--- |
| `bg_canvas` | `#F8FAFC` | Window background, sidebar | — |
| `bg_surface` | `#FFFFFF` | File table, inputs, dialogs | — |
| `bg_subtle` | `#F1F5F9` | Hover row, toolbar strip | — |
| `text_primary` | `#0F172A` | Primary filenames, headings | 17.85:1 on `#FFFFFF` (PASS) |
| `text_secondary` | `#475569` | File sizes, dates, types | 7.58:1 on `#FFFFFF` (PASS) |
| `accent` | `#1D4ED8` | Active selection, primary CTA, focus ring | 6.70:1 w/ `#FFFFFF` (PASS) |
| `border` | `#CBD5E1` | Hairline dividers, splitters | — |
| `danger` | `#B91C1C` | Permanent delete CTA, errors | 6.47:1 w/ `#FFFFFF` (PASS) |

### Dark Theme
| Token | Hex | Usage | Contrast Verified |
| :--- | :--- | :--- | :--- |
| `bg_canvas` | `#0F172A` | Window background, sidebar | — |
| `bg_surface` | `#1E293B` | File table, inputs, dialogs | — |
| `bg_subtle` | `#334155` | Hover row, toolbar strip | — |
| `text_primary` | `#F8FAFC` | Primary filenames, headings | 17.06:1 on `#0F172A` (PASS) |
| `text_secondary` | `#CBD5E1` | File sizes, dates, types | 9.85:1 on `#1E293B` (PASS) |
| `accent` | `#60A5FA` | Active selection, primary CTA, focus ring | 7.02:1 w/ `#0F172A` (PASS) |
| `border` | `#475569` | Hairline dividers, splitters | — |
| `danger` | `#F87171` | Permanent delete CTA, errors | 6.45:1 w/ `#0F172A` (PASS) |
