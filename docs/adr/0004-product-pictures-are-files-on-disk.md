# Product pictures are files on disk

The myshop port deliberately keeps **no blob column**: `storefront_media` rows carry
only the `storage_key` plus the `sha256` / `byte_size` / dimension pins, and the
`c=media` route re-derives the deterministic placeholder image from the key. Real
owner-uploaded pictures cannot be generated, so the 2026-12-07 grill decided they
become **PNG files under a media root** — `MYSHOP_MEDIA_DIR`, default
`$HOME/myshop/media` — at `<root>/<slug>/<file>`, the `<slug>/<file>` taken from the
row's `storage_key`. The route is disk-first: file present → serve it; absent →
re-derive the placeholder as before. Every upload updates the row's pins to the stored
bytes, so the DB stays blob-free and the served bytes stay verifiable against the pins.

## Considered Options

- **A blob column in `storefront_media`** — rejected: reverses the port's no-blob
  decision; DB backup/size pressure for image payloads.
- **An Apache-served static dir inside the install tree** — rejected: the install tree
  is rsynced on every `deploy-myshop`, so runtime uploads would be clobbered or need a
  separate alias + vhost change; the media root lives outside the install tree.
- **External object storage (S3-style)** — rejected: out of PoC scope.

## Consequences

- Picture files live outside the repo and the install tree: backup/migration must cover
  the media root; the `deploy-myshop` smoke deliberately does not touch it.
- Product deletion keeps the file (soft-delete philosophy): pinned `c=media` URLs keep
  serving disk bytes after deletion.
- The deterministic generator remains the universal fallback — the census and every
  product without an upload render byte-identically to before.