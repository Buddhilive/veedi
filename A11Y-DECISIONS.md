# Accessibility Decisions (A11Y-DECISIONS.md)

**Target Profile**: Standard (AA) — WCAG 2.2 AA / EN 301 549.

## Component Pattern Choices

| Component | Pattern / Decision | Rationale |
| :--- | :--- | :--- |
| Sidebar Drives & Folders | WAI-ARIA APG Tree View (`role="tree"`, roving `tabindex`, `aria-expanded` on folders only, `level`/`setsize`/`posinset` for lazy branches) | Navigating a hierarchical filesystem tree requires arrow-key expand/collapse distinct from selection (`Space`) and activation (`Enter`). |
| File Listing | WAI-ARIA APG Table / Grid (`role="table"`, `columnheader` with sort direction, `row`, `cell`) | Tabular metadata (`Name`, `Size`, `Type`, `Date Modified`) requires column header association and keyboard row navigation. |
| Confirmation & Conflict Modals | Focus-trapped modal dialog (`Esc` closes and restores focus to invoking control) | Prevents keyboard focus from escaping behind destructive permanent-delete or file-conflict prompts. |
| Directory Load & Search Status | Polite status announcements (`aria-busy` / status region) | Screen-reader users receive feedback when async directory enumeration or recursive search completes. |
