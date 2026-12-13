# Accessibility Verification Report (REPORT.md)

## Validation Context
- **Feature/Epic:** Windows File Explorer (`veedi`)
- **Test Date:** 12/13/2026
- **Covers interface as of:** `001-implement-file-explorer` initial implementation
- **Standard version:** 2.5.0
- **Compliance Status:** ⚠️ CONDITIONAL (Automated contrast & Rust checks pass; interactive NVDA screen-reader walkthrough pending human desktop run)
- **Verification Independence:** self-reported — automated checks run via `terminal-runner`; interactive desktop screen-reader verification pending
- **Static gate (`verify-a11y.py`):** FAIL (4 error(s), 5 warning(s) on initial run before `REPORT.md` template fields were added; note `.buddhi/graphs/tree-graph.html` is a generated graph artifact, not app UI) — run on: 2026-12-13

## 1. Technical Verification
- [x] **Native Semantics (`cpui` + AccessKit):** Sidebar uses `ui.tree`, file list uses `ui.table`, modals use `ui.alert_dialog` / `ui.dialog`, and navigation uses `ui.breadcrumb` and `ui.tabs`.
- [ ] **Desktop Screen Reader Verification:** Not verified in headless session — requires interactive Windows NVDA desktop run (`guide-treeview`, `guide-tables`, `guide-modals`, `guide-navigation`).

## 2. Tab Order and Focus Management
- [x] **Keyboard Shortcuts & Focus:** Verified by code inspection in `src/ui/mod.rs`, `src/ui/toolbar.rs`, and `src/ui/dialogs.rs` (`Ctrl+L`, `Ctrl+F`, `Ctrl+H`, `Ctrl+T`/`W`/`Tab`, `F2`, `F5`, `Alt+Left/Right/Up`, `Delete`/`Shift+Delete`, `Esc` dismissal).

## 3. Behavior and Task Return
- [ ] **Screen Reader Test:** Not verified in headless session — requires interactive NVDA + Windows AccessKit walkthrough.
  - Scenarios to run: `guide-treeview`, `guide-tables`, `guide-modals`, `guide-navigation`

## 4. Visual Perception and Comprehension
- [x] **Text & UI Contrast:** Measured via `buddhi scripts contrast`:

  | Pair | Foreground | Background | Ratio | Floor | Result |
  | :--- | :--- | :--- | ---: | ---: | :--- |
  | Light primary text | #0F172A | #FFFFFF | 17.85:1 | 4.5:1 | ✅ |
  | Light secondary text | #475569 | #FFFFFF | 7.58:1 | 4.5:1 | ✅ |
  | Light accent CTA | #FFFFFF | #1D4ED8 | 6.70:1 | 4.5:1 | ✅ |
  | Light danger CTA | #FFFFFF | #B91C1C | 6.47:1 | 4.5:1 | ✅ |
  | Dark primary text | #F8FAFC | #0F172A | 17.06:1 | 4.5:1 | ✅ |
  | Dark secondary text | #CBD5E1 | #1E293B | 9.85:1 | 4.5:1 | ✅ |
  | Dark accent CTA | #0F172A | #60A5FA | 7.02:1 | 4.5:1 | ✅ |
  | Dark danger CTA | #0F172A | #F87171 | 6.45:1 | 4.5:1 | ✅ |

## 5. Time-Based Media and Motion
N/A — no time-based media.
