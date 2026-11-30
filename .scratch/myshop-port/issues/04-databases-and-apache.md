# 04 — Provision the databases and Apache deployment target

Type: task
Status: resolved

## Question

Prepare the runtime environment per spec §7:

- create MySQL databases `myshop` and `test-myshop` (local socket
  `/run/mysqld/mysqld.sock`, user `fg`, no password; verify with `SHOW DATABASES`)
- create `/opt/www/myshop/` and `/opt/www/myshop/sessions/`
- add a `myshop` directory block with `+ExecCGI` to the enabled vhost conf —
  template: spider7's block in `/etc/apache2/sites-enabled/spider6.conf` — so that
  `/myshop/myshop.cgi` will execute and `/myshop/static/` will serve
- drop a placeholder file under `/opt/www/myshop/static/` and verify Apache serves
  it; reload Apache to apply the conf

Record in the answer: which conf file was edited, the exact block added, all paths
created, and the verification outputs.

## Answer

Resolved 2026-12-01. **No databases or vhost edits remain outstanding**: both
databases exist, both webroot paths exist with the placeholder, and Apache is
serving and executing CGIs from the user-provided vhost.

**Apache conf (user-provided):**
`/etc/apache2/sites-enabled/myshop.conf` (symlink to `sites-available/myshop.conf`),
a dedicated `<VirtualHost *:80>` with `ServerName myshop`,
`DocumentRoot /opt/www/myshop`, `AddHandler cgi-script .cgi`, and a
`<Directory /opt/www/myshop>` block carrying `Require all granted`,
`Options +ExecCGI +Includes +FollowSymLinks`, `DirectoryIndex myshop.cgi`.
The agent did not touch any conf: `spider6.conf` (the ticket's original target,
carrying spider7's template block) is unmodified — no agent-added myshop block
exists anywhere (verified: no `myshop` string in `spider6.conf`, mtime
2026-11-19). Note the URL shape is the hostname form
(`http://myshop/myshop.cgi`, `/etc/hosts`: `127.0.0.1 myshop`), not a path
under the spider6 vhost — ticket 15's e2e host pin should follow this.

**Databases (as `fg`, no password, socket `/run/mysqld/mysqld.sock`):**
`CREATE DATABASE myshop;` and `CREATE DATABASE \`test-myshop\`;` applied.
Verification, `mysql -u fg --socket /run/mysqld/mysqld.sock -e "SHOW DATABASES;"`
(grep-filtered output):

```
Database
myshop
test-myshop
```

No tables created (ticket 04 scope: CREATE DATABASE only).

**Paths created (all owned `fg:fg`; `/opt/www` is fg-writable, no root needed):**
- `/opt/www/myshop/`
- `/opt/www/myshop/sessions/`
- `/opt/www/myshop/static/placeholder.txt` (proof-only; ticket 14's
  `rsync -a --delete` replaces it)

**Serving verification (all 2026-12-01, against the user's live vhost):**
- `curl -sS -w "\nHTTP %{http_code}\n" http://myshop/static/placeholder.txt`
  → `200`, body:
  `myshop static placeholder (ticket 04 proof-only; replaced by deploy-myshop rsync in ticket 14)`
  (equivalent: `curl -H "Host: myshop" http://localhost/static/placeholder.txt` → 200)
- ExecCGI proven with a throwaway `/opt/www/myshop/cgiprobe.cgi`
  (`#!/bin/sh` printing `Content-Type: text/plain` + one line), then removed:
  `curl -sS http://myshop/cgiprobe.cgi` → `200`, body
  `ExecCGI probe ok (ticket 04, deleted after run)` — so
  `http://myshop/myshop.cgi` will execute once ticket 05 installs a binary there.
- No reload was needed from the agent side: the user's conf was live when
  verified (both curls returned 200).
