# Runs inside docker.io/library/postgres:17 as its command: starts Postgres and keeps eight clients of pgbench at work.
export POSTGRES_PASSWORD=lab POSTGRES_HOST_AUTH_METHOD=trust PGUSER=postgres PGHOST=/var/run/postgresql
docker-entrypoint.sh postgres -c shared_buffers=256MB -c max_connections=50 > /var/log/pg.log 2>&1 &
until psql -h 127.0.0.1 -c 'select 1' > /dev/null 2>&1; do sleep 0.2; done; sleep 1
until psql -h 127.0.0.1 -c 'select 1' > /dev/null 2>&1; do sleep 0.2; done
createdb bench; pgbench -q -i -s 10 bench > /dev/null 2>&1; psql -q bench -c 'create extension amcheck; create extension pageinspect' ; touch /dev/shm/ready
while :; do pgbench -n -c 8 -j 2 -T 3600 -P 2 bench >> /dev/shm/bench.log 2>&1; done
