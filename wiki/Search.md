# Search

## Quick filter

The search field in the toolbar filters the current folder as you type. It is a case-insensitive substring match, or a glob when the text contains `*` or `?` (for example `*.rs` or `photo?.png`). The **x** button clears it.

## Recursive search

Press `Ctrl+F` (or the search icon in the toolbar) to open the search row, type a query and press **Enter**. Manatee walks the current folder recursively and streams results into the view with a progress bar.

- Results can be selected, copied, moved, trashed or opened like normal entries.
- `Esc` closes the search row and clears the search.
- A search is cancelled automatically when you leave the folder or close the tab.

## Tips

- Use `*` and `?` for wildcard searches.
- Combine with the quick filter to narrow results further.
- Large trees are capped at 5000 matches to keep the UI responsive.