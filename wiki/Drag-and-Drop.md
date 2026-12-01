# Drag and drop

Manatee supports drag & drop between **any two locations in the window**.

## What you can drop onto

- **A folder** in the icon or details view.
- **The empty area of a pane** (the pane's current folder).
- **A tab** — targets that tab's folder and activates the tab.
- **A breadcrumb segment** — targets that folder.
- **The sidebar** — Places, Bookmarks, Recent entries and Devices.
- **Trash** — dropping there moves the items to the Trash.

## Copy vs move

- Drop normally to **move**.
- Hold **Ctrl** (or **Cmd**) while dropping to **copy**.

Dropping into the same folder is a no-op, and dropping a folder into itself is blocked.

## Spring-loaded folders

While dragging, **hover over a tab or a folder for a moment**:

- Hovering a **tab** switches to it.
- Hovering a **folder** (in the view, breadcrumb or sidebar) navigates into it.

This lets you drill down several levels without letting go. Moving to a different target re-arms the timer.

## Auto-scroll

Hold the drag near the **bottom** edge of the file view to scroll down, or near the **top** edge to scroll up. The closer to the edge, the faster it scrolls.

## Dropping from other apps

Drag files from another application onto a pane: a highlight shows where they will land, and releasing copies them in (conflicts are handled the same way).