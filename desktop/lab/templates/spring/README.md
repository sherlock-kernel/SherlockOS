# {{name}}

A Spring Boot API (Java 21, Maven) and its PostgreSQL database in Docker.

```sh
make db-up     # PostgreSQL in Docker (compose.yaml), ready when the command returns
make run       # the app on http://localhost:8080
make test      # the tests, against the dev database
make db-down   # stop the database; make db-reset also deletes its data
```

The first build downloads Spring Boot and its dependencies (Maven needs the network once).

## The database

The app reads `DATABASE_URL`, `DATABASE_USER` and `DATABASE_PASSWORD`; without them it uses
the dev database of `compose.yaml` (`jdbc:postgresql://localhost:5432/app`, user `app`).
Its password, `dev-only-password`, is a **dev-only** one: the database listens on 127.0.0.1
only. Set real credentials through the environment, never in a file of the repository.

Port 5432 taken by another project? `DB_PORT=5433 make db-up`, then
`DATABASE_URL=jdbc:postgresql://localhost:5433/app make run`.
