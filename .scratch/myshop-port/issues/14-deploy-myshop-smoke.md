# 14 — deploy-myshop: static build, install, five smoke checks

Type: task
Status: open
Blocked by: 04, 11, 13

## Question

Write `deploy-myshop` (repo root, modeled on
`/home/fg/dev/spider7/deploy-app`) and run it end-to-end:

- `cargo rustc --release -p app --bin myshop` with the spider7 ADR-0006 flag set
  (`-C target-feature=+crt-static -C relocation-model=static -C link-args=-static
  -C debuginfo=2 -C strip=none`)
- verify "not a dynamic executable" via `file` before installing
- install `/opt/www/myshop/myshop.cgi` + `rsync -a --delete` of
  `crates/app/static/` → `/opt/www/myshop/static/`; ensure the sessions dir
  exists
- `--smoke` with the five checks in spec §7 (no-DB 404 for `m=bogus`; storefront
  home + office asset links resolve; media route returns census PNG bytes +
  `Content-Type`; live office theme-save + storefront `do_place` against
  `test-myshop` via the socket with a throwaway `MYSHOP_SESSIONS_DIR`;
  memory-guard trip → exit 101 with a symbolized `myshop` frame)

Record in the answer: the script's structure, each smoke check's result, and the
installed paths.
