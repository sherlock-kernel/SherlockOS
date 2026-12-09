import pg from "pg";

// DATABASE_URL when set, else the dev database of compose.yaml (make db-up).
// DEV ONLY: never put a real password in this file.
export const databaseUrl =
  process.env.DATABASE_URL ??
  "postgres://app:dev-only-password@localhost:5432/app";

export const pool = new pg.Pool({ connectionString: databaseUrl });

export async function version() {
  const { rows } = await pool.query("select version()");
  return rows[0].version;
}
