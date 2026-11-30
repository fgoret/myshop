# Four-crate mirror of the spider7 workspace

MyShop's domain code (the table descriptors and types for stores, products, orders,
theme settings) lives in its own `core` crate (`models/shop`), mirroring
spider7's `common ← core ← {app, mock}` workspace shape, even though today only one
consumer (the `app` binary) would use it. The framework layout is followed over
minimum structure: spider7's port discipline, provenance/blast-radius conventions,
and the ADR-0011 mock-as-single-test-data-source all presume this shape, and a
future second consumer (a JSON API crate, a CLI tool) can attach without a shuffle.

**Considered options**: fold `models/shop` into the `app` crate (three crates —
simpler now, but domain types sit inside the binary crate and a later consumer
forces a split); fold `mock` in too (two crates — breaks the ADR-0011 convention
and spider7's test story).
