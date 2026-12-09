# {{name}}

A Node.js API (Node 22, the `pg` client) and its PostgreSQL database in Docker.

```sh
make db-up     # PostgreSQL in Docker (compose.yaml), ready when the command returns
make run       # npm install, then the app on http://localhost:3000
make test      # the tests (node --test), against the dev database
make db-down   # stop the database; make db-reset also deletes its data
```

`npm install` downloads `pg` (npm needs the network once).

## The database

The app reads `DATABASE_URL`; without it, it uses the dev database of `compose.yaml`
(`postgres://app:…@localhost:5432/app`). Its password, `dev-only-password`, is a **dev-only**
one: the database listens on 127.0.0.1 only. Set real credentials through the environment,
never in a file of the repository.

Port 5432 taken by another project? `DB_PORT=5433 make db-up`, then
`DATABASE_URL=postgres://app:dev-only-password@localhost:5433/app make run`.
