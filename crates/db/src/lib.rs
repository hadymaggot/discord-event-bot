pub mod models;
pub mod queries;
pub mod time;

use sqlx::postgres::PgPoolOptions;
use sqlx::PgPool;

/// Creates the connection pool and immediately runs any pending migrations.
/// Called at startup by both the `bot` and `web` processes, so a self-hosted
/// deployment never needs a separate manual migration step.
pub async fn connect_and_migrate(database_url: &str) -> anyhow::Result<PgPool> {
    let pool = PgPoolOptions::new()
        .max_connections(10)
        .connect(database_url)
        .await?;

    sqlx::migrate!("./migrations").run(&pool).await?;

    Ok(pool)
}
