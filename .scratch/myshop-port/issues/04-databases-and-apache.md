# 04 — Provision the databases and Apache deployment target

Type: task
Status: open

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
