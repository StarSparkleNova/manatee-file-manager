# Archives

## Create an archive

Select one or more files/folders, right-click and choose **Compress…**. Pick a format:

- **Tar archive (gzip)** — `.tar.gz`
- **Tar archive (xz)** — `.tar.xz`
- **ZIP archive** — `.zip`

The archive is created in the current folder (or the destination you choose) and the operation runs in the background with progress and cancel.

## Extract

Right-click an archive and choose:

- **Extract Here** — creates a new folder named after the archive and unpacks into it.
- **Extract to…** — unpacks into the current folder.

Supported formats: `.zip`, `.tar`, `.tar.gz`, `.tgz`, `.tar.xz`, `.txz`, `.tar.bz2`, `.tar.zst`, `.7z`, `.rar` (the latter two need `7z` installed).

Archives are checked for unsafe members (absolute paths or `..`) before extraction.