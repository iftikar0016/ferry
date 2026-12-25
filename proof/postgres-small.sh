# Runs inside docker.io/library/postgres:17 as its command: Postgres, and a client that sells something four times a second.
export POSTGRES_HOST_AUTH_METHOD=trust PGUSER=postgres
docker-entrypoint.sh postgres > /var/log/pg.log 2>&1 &
until psql -h 127.0.0.1 -c 'select 1' > /dev/null 2>&1; do sleep 0.2; done
createdb bench 2>/dev/null; pgbench -q -i -s 2 bench > /dev/null 2>&1; psql -q bench -c 'create extension if not exists amcheck' ; touch /dev/shm/ready
while :; do pgbench -n -c 1 -R 4 -T 3600 -P 5 bench >> /dev/shm/bench.log 2>&1; done
