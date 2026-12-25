# Runs inside a machine in which Postgres was at work under pgbench when it was pushed (proof/postgres.sh), and says
# whether the database is whole: the four sums that every transaction of pgbench keeps equal, whether the clients that came
# along still work, and, by Postgres's own checker, whether every table and index is as it must be.
export PGUSER=postgres PGHOST=127.0.0.1
one() { psql -At bench -c "$1"; }
one "begin isolation level repeatable read; select 'sums', (select sum(abalance) from pgbench_accounts), (select sum(tbalance) from pgbench_tellers), (select sum(bbalance) from pgbench_branches), (select sum(delta) from pgbench_history), (select count(*) from pgbench_history); commit" |
  awk -F'|' '$1 == "sums" { print ($2 == $3 && $3 == $4 && $4 == $5) ? "sums agree" : "SUMS DIFFER", $0 }'
before=$(one "select count(*) from pgbench_history"); sleep 3; after=$(one "select count(*) from pgbench_history")
echo "clients at work: $(one "select count(*) from pg_stat_activity where application_name = 'pgbench'"); transactions in 3 s: $((after - before))"
tail -2 /dev/shm/bench.log
pg_amcheck -d bench --heapallindexed 2>&1 | tail -3
pg_amcheck -d bench --heapallindexed > /dev/null 2>&1 && echo "tables and indexes whole" || echo "TABLES OR INDEXES BROKEN"
echo "bad words in the log: $(grep -ciE 'panic|corrupt|invalid page' /var/log/pg.log)"
