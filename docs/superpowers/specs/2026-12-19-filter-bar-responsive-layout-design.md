# Filter bar responsive layout

## Goal and scope

Balance the five filter-bar groups without clipping: Search, Type, Drive,
Month, and Clear all filters plus Scan. Change only the Part 2 layout and
directly related tests. Preserve the existing shared split-row behavior used
by the results toolbar.

## Layout

Choose explicit rows based on available content width, accounting for actual
group widths and gaps. Window widths below refer to the headless test viewport;
the implementation must account for panel and card padding.

| Viewport | Rows |
| --- | --- |
| 1280 px | Search, Type, Drive, Month, Clear + Scan |
| 900 px | Search, Type, Drive, Month; then Clear + Scan |
| 760 px | Search; then Type and Drive; then Month and Clear + Scan |
| 440 px | Search; Type; Drive; Month; Clear + Scan |

At 900 px, use Search on the first row and Type, Drive, Month, and
Clear + Scan on the second only if the preferred four-filter row does not fit.
At intermediate widths, select an arrangement that fits the available width
without clipping. Reserve adequate space for each indivisible group, including
on the first rendered frame. In the 760 px pattern, allocate equal-width
cells to the two groups in each paired row.

A Search-only row occupies the row, while its input width stays within the
existing 200–235 px bounds. Use 6 px spacing inside groups, 8 px horizontally
between groups and vertically between rows, and 8 px before the folder-scope
strip. Keep Clear all filters and Scan together on one row.

## Preserved behavior

Do not change filter logic, actions, scan-menu mapping or enablement, ComboBox
ID salts, the `scan_controls` ScrollArea ID or height bounds, input frames,
painted icons, or the plain Scan button. Do not change the header, results
views, dialogs, or theme. Keep the existing vertical scrolling behavior when
the stacked controls exceed the available control height.

## Verification

Update the existing headless layout tests to inspect rendered group bounds,
clip rectangles, and row membership at 1280, 900, 760, and 440 px, including
the first frame. Verify equal paired cells, group and row spacing, the folder
strip gap, input width, and Clear + Scan sharing a row. Account for the
existing vertical scroll viewport when checking stacked rows. Verify existing
actions and enablement remain intact.

Run `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
`cargo test` on a machine with the Rust/MSVC toolchain.
